import json,re,time,random,urllib.request,urllib.parse,urllib.error,os
W="http://localhost:4100";M="http://localhost:4105/api/v1";D=os.path.dirname(os.path.abspath(__file__))
class B:
    def __init__(s,c=None,ws=None,ip=None): s.c=dict(c or {}); s.ws=ws; s.ip=ip
    def __call__(s,m,p,d=None,raw=False):
        H={"Content-Type":"application/json","Origin":W,"Sec-Fetch-Site":"same-origin","Cookie":"; ".join(f"{k}={v}" for k,v in s.c.items())}
        if s.ip: H["X-Forwarded-For"]=s.ip
        if s.ws: H["X-Workspace-Id"]=s.ws
        q=urllib.request.Request(W+"/api"+p,method=m,headers=H,data=json.dumps(d).encode() if d is not None else None)
        try: r=urllib.request.urlopen(q,timeout=30)
        except urllib.error.HTTPError as e: r=e
        for c in r.headers.get_all("Set-Cookie") or []:
            k,v=c.split(";")[0].split("=",1); s.c[k]=v
        t=r.read().decode()
        try: b=json.loads(t) if t else {}
        except ValueError: b={"text":t[:200]}
        if raw: return r.status,b
        assert r.status<300,(m,p,r.status,b); return b.get("data")
def mails(to): return json.load(urllib.request.urlopen(M+"/search?"+urllib.parse.urlencode({"query":f'to:"{to}"'})))["messages"]
def mail(to,rx,skip=0):
    for _ in range(60):
        for x in mails(to)[:max(1,len(mails(to))-skip)]:
            f=re.search(rx,json.load(urllib.request.urlopen(M+"/message/"+x["ID"]))["Text"])
            if f: return f.group(f.lastindex or 0)
        time.sleep(.5)
    raise SystemExit("no mail "+to)
def cpf():
    d=[random.randrange(10) for _ in range(9)]
    for n in (9,10): d.append(sum(x*(n+1-i) for i,x in enumerate(d))*10%11%10)
    return "".join(map(str,d))
phone=lambda:"119%08d"%random.randrange(10**8)
def signup(who,account=True):
    b=B(); n=random.randrange(10**7,10**8); p=dict(name=f"{who} Exemplo",email=f"{who.lower()}.{n}@example.com",phone=f"119{n}",password=f"Senha-longa-{n}!")
    b("POST","/sign-ups",{**p,"terms":True,"terms_version":"0.1"})
    b("POST","/sign-ups/current/email/confirm",{"code":mail(p["email"],r"\b\d{6}\b")}); b("POST","/sign-ups/current/phone/confirm",{"code":mail(f"55{p['phone']}@whatsapp.localhost",r"\b\d{6}\b")})
    if account: b("POST","/workspaces",{"name":f"Conta {who}","document_type":"cpf","document":cpf()}); p["ws"]=b("GET","/me")["workspace"]["id"]
    p["cookies"]=b.c; return p
def load(): return json.load(open(D+"/state.json"))
def save(s): json.dump(s,open(D+"/state.json","w"),indent=1)
def sess(p): return B(p["cookies"],p.get("ws"))
def enter(p,password=None):
    b=B(); r=b("POST","/sign-in",{"email":p["email"],"password":password or p["password"]},raw=True)
    if r[0]==200:
        b.ws=p.get("ws")
        if b.ws and b("GET","/me")["workspace"] is None: b.ws=None; b("PUT","/active-workspace",{"workspace_id":p["ws"]}); b.ws=p["ws"]
    return r[0],b
def contacts(b): return {c["name"]:c for c in b("GET","/contacts?per_page=100")}
def add(b,name): return b("POST","/contacts",{"name":name,"whatsapp":phone(),"document":{"type":"cpf","value":cpf()}},raw=True)
fails=[]
def check(what,ok,got=""):
    print(("PASS " if ok else "FAIL ")+what,got if not ok or got!="" else ""); ok or fails.append(what)
