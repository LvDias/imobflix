use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::extract::connect_info::{ConnectInfo, Connected, IntoMakeServiceWithConnectInfo};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::serve::{IncomingStream, Listener};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Sleep, sleep};

use crate::bodies::Slot;

/// The answer that a connection is sending, when it has a limit. It is of the connection and not of the body,
/// which the server lets go before everything was written.
#[derive(Clone, Default)]
pub struct Sending(Arc<Mutex<Option<Limited>>>);

struct Limited {
    ends: Pin<Box<Sleep>>,
    _slot: Slot,
}

impl Sending {
    /// The slot is free again when the connection ends, or with its next request.
    pub fn limit(&self, slot: Slot, time: Duration) {
        self.set(Some(Limited {
            ends: Box::pin(sleep(time)),
            _slot: slot,
        }));
    }

    fn set(&self, limited: Option<Limited>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = limited;
    }

    /// Only a write that waits for the other side is cut.
    fn cut<T>(
        &self,
        context: &mut Context<'_>,
        written: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if written.is_ready() {
            return written;
        }
        match &mut *self.0.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(limited) => limited
                .ends
                .as_mut()
                .poll(context)
                .map(|()| Err(io::ErrorKind::TimedOut.into())),
            None => Poll::Pending,
        }
    }
}

pub struct Connections(pub TcpListener);

impl Listener for Connections {
    type Io = Connection;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let (stream, address) = Listener::accept(&mut self.0).await;
        let sending = Sending::default();
        (Connection { stream, sending }, address)
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.0.local_addr()
    }
}

pub struct Connection {
    stream: TcpStream,
    sending: Sending,
}

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write(context, bytes);
        self.sending.cut(context, written)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        pieces: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write_vectored(context, pieces);
        self.sending.cut(context, written)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}

#[derive(Clone)]
pub struct Caller {
    address: SocketAddr,
    sending: Sending,
}

impl Connected<IncomingStream<'_, Connections>> for Caller {
    fn connect_info(stream: IncomingStream<'_, Connections>) -> Self {
        Self {
            address: *stream.remote_addr(),
            sending: stream.io().sending.clone(),
        }
    }
}

/// Each request has the address of the other side, as with the listener of Tokio, and the `Sending` of its connection.
pub fn service(router: Router) -> IntoMakeServiceWithConnectInfo<Router, Caller> {
    router
        .layer(middleware::from_fn(with_its_connection))
        .into_make_service_with_connect_info()
}

async fn with_its_connection(
    ConnectInfo(caller): ConnectInfo<Caller>,
    mut request: Request,
    next: Next,
) -> Response {
    caller.sending.set(None);
    let extensions = request.extensions_mut();
    extensions.insert(ConnectInfo(caller.address));
    extensions.insert(caller.sending);
    next.run(request).await
}
