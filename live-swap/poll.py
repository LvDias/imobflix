import sys,time,urllib.request,urllib.error,signal
bad=[];n=0;stop=False
def end(*_):
    global stop; stop=True
signal.signal(signal.SIGTERM,end)
while not stop:
    a=time.time();n+=1
    try: c=urllib.request.urlopen("http://localhost:4100/api/health",timeout=2).status
    except urllib.error.HTTPError as e: c=e.code
    except Exception: c=0
    if c!=200: bad.append(time.time())
    time.sleep(max(0,.1-(time.time()-a)))
print(f"  site out while the containers changed: {bad[-1]-bad[0]:.1f}s, {len(bad)} of {n} checks failed" if bad else f"  site never out, {n} checks")
