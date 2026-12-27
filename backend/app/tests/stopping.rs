//! Runs the program itself, because the signal and the end of the process are what is tested.
#![cfg(test)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, ExitStatus};
use std::thread::sleep;
use std::time::{Duration, Instant};

use sqlx::{ConnectOptions, PgPool};

const CONTINUE: &[u8] = b"HTTP/1.1 100 Continue\r\n\r\n";
const BODY: &str = r#"{"email":"not an e-mail","password":"x"}"#;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Running {
    fn start(addr: &str, pool: &PgPool) -> Self {
        let key = |digit: &str| digit.repeat(64);
        let child = Command::new(env!("CARGO_BIN_EXE_app"))
            .env_clear()
            .envs([
                ("APP_ENV", "development"),
                ("APP_ADDR", addr),
                ("RUST_LOG", "off"),
                ("WEB_URL", "http://localhost:3000"),
                ("S3_ENDPOINT", "http://127.0.0.1:9"),
                ("S3_REGION", "us-east-1"),
                ("S3_BUCKET", "invented"),
                ("S3_ACCESS_KEY", "invented"),
                ("S3_SECRET_KEY", "invented"),
            ])
            .env("AUTH_HMAC_KEY", key("1"))
            .env("AUTH_ENCRYPTION_KEY", key("2"))
            .env("AUTH_JWT_KEY", key("3"))
            .env(
                "DATABASE_URL",
                pool.connect_options().to_url_lossy().as_str(),
            )
            .spawn()
            .unwrap();
        Self(child)
    }

    fn signal(&self, name: &str) {
        let pid = self.0.id().to_string();
        let sent = Command::new("kill").args(["-s", name, &pid]).status();
        assert!(sent.unwrap().success());
    }

    fn end(&mut self) -> ExitStatus {
        let from = Instant::now();
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status;
            }
            assert!(from.elapsed() < Duration::from_secs(5), "still running");
            sleep(Duration::from_millis(20));
        }
    }
}

fn connect(addr: &str) -> TcpStream {
    let from = Instant::now();
    loop {
        match TcpStream::connect(addr) {
            Ok(stream) => return stream,
            Err(error) => assert!(from.elapsed() < Duration::from_secs(20), "{error}"),
        }
        sleep(Duration::from_millis(50));
    }
}

#[sqlx::test(migrations = false)]
async fn a_slow_request_is_answered_in_full_and_then_the_process_ends(pool: PgPool) {
    for signal in ["TERM", "INT"] {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = free.local_addr().unwrap().to_string();
        drop(free);
        let mut app = Running::start(&addr, &pool);
        let mut slow = connect(&addr);
        let (first, rest) = BODY.split_at(10);
        write!(
            slow,
            "POST /api/sign-in HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost:3000\r\n\
             Content-Type: application/json\r\nExpect: 100-continue\r\nContent-Length: {}\r\n\r\n{first}",
            BODY.len()
        )
        .unwrap();
        // The program says so when it starts to read the body: before that, it may not have taken the request yet.
        slow.set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let mut reading = [0; CONTINUE.len()];
        slow.read_exact(&mut reading).unwrap();
        assert_eq!(&reading, CONTINUE);

        app.signal(signal);
        let from = Instant::now();
        while TcpStream::connect(&addr).is_ok() {
            assert!(from.elapsed() < Duration::from_secs(5), "it still accepts");
            sleep(Duration::from_millis(20));
        }
        sleep(Duration::from_millis(300));
        assert!(app.0.try_wait().unwrap().is_none(), "it did not wait");
        slow.write_all(rest.as_bytes()).unwrap();

        let mut answer = String::new();
        slow.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let length = format!("content-length: {}\r\n", body.len());
        assert!(head.starts_with("HTTP/1.1 422"), "{answer}");
        assert!(format!("{head}\r\n").contains(&length), "{answer}");
        assert!(body.ends_with('}'), "{answer}");
        assert!(app.end().success());
    }
}
