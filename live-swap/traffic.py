import sys,threading,collections,os
ONE=os.environ.get("ONE")=="1"
from lib import *
s=load(); T=float(sys.argv[1]); out=[]; t0=time.time(); lock=threading.Lock()
def rec(kind,f):
    a=time.time()
    try: r=f()
    except Exception as e: r=(0,repr(e))
    with lock: out.append((round(a-t0,2),round(time.time()-a,3),kind,r[0],None if 200<=r[0]<300 else r[1]))
    return r
def reader(w):
    b=sess(s[w])
    while time.time()-t0<T: rec("read",lambda:b("GET","/contacts",raw=True)); rec("me",lambda:b("GET","/me",raw=True)); time.sleep(.05)
def writer(w,n):
    b=sess(s[w]); i=0
    while time.time()-t0<T: rec("write "+w,lambda:b("POST","/contacts",{"name":f"carga-{w}-{n}-{i}","whatsapp":phone()},raw=True)); i+=1; time.sleep(.1)
def crosser():
    b=sess(s["Ana"]); b.ws=s["Bia"]["ws"]; i=0
    while time.time()-t0<T: rec("cross",lambda:b("POST","/contacts",{"name":f"carga-cruzada-{i}","whatsapp":phone()},raw=True)); i+=1; time.sleep(.5)
def two(kind):  # one person with an account and two invitations at once
    hosts=[sess(s["Ana"]),sess(s["Bia"])]; sent=0
    while time.time()-t0<T:
        try:
            p,b=person(); a,z=[rec("invite",lambda h=h:h("POST","/invitations",{"email":p["email"],"role":"broker"},raw=True)) for h in hosts]; sent+=1
            if a[0]!=201 or z[0]!=201: raise RuntimeError(("invite",a,z))
            ids=[x[1]["data"]["id"] for x in (a,z)]; ws=[h.ws for h in hosts]; toks={}
            for _ in range(60):
                for m in mails(p["email"]):
                    x=json.load(urllib.request.urlopen(M+"/message/"+m["ID"]))["Text"]; f=re.search(r"#token=(\S+)",x)
                    if f: toks[m["ID"]]=f.group(1)
                if len(toks)==2: break
                time.sleep(.2)
            was=b("GET","/me"); both=[]
            for tok in toks.values():
                n=B(b.c,ip=b.ip); d=n("POST","/opened-invitation",{"token":tok}); both.append((n,d))
            if kind=="tabs":   # same browser: the second one opened wins the cookie, the page still shows the first
                one=B(b.c,ip=b.ip)
                for tok in toks.values(): d=one("POST","/opened-invitation",{"token":tok}); last=d
                shown=[i for i in ids if i!=last.get("id")][0] if last.get("id") else ids[0]
                x=rec("tabs: stale page",lambda:one("POST","/opened-invitation/accept",{"invitation_id":shown},raw=True)); me=one("GET","/me")
                if last.get("id"):
                    ok=x[0]==409 and x[1]["error"]["code"]=="invitation_changed" and len(me["workspaces"])==1
                    y=rec("tabs: right page",lambda:one("POST","/opened-invitation/accept",{"invitation_id":last["id"]},raw=True)); ok=ok and y[0]==200
                else: ok=x[0] in (200,409)
            else:              # two browsers accept at the same instant
                res=[]; gate=threading.Barrier(2)
                def go(n,d):
                    gate.wait(); body={"invitation_id":d["id"]} if d.get("id") else {}
                    res.append(rec("at once",lambda:n("POST","/opened-invitation/accept",body,raw=True)))
                th=[threading.Thread(target=go,args=x) for x in both]; [x.start() for x in th]; [x.join() for x in th]; ok=all(x[0] in (200,409) for x in res) and (not NEW or all(x[0]==200 for x in res)); 
            me=b("GET","/me"); moved.append(me["workspace"]!=was["workspace"]); pairs.append((kind,ok,len(me["workspaces"]),round(time.time()-t0,1)))
            if sent>=3: hosts=[b,hosts[0]]; b.ws=me["workspace"]["id"]; sent=0
        except BaseException as x: broke.append((round(time.time()-t0,1),repr(x)[:300]))
        time.sleep(.2)
def person():
    b=B(ip=f"198.18.{random.randrange(256)}.{random.randrange(1,255)}"); n=random.randrange(10**7,10**8); p=dict(name="Rui Exemplo",email=f"rui.{n}@example.com",phone=f"119{n}",password=f"Senha-longa-{n}!")
    b("POST","/sign-ups",{**p,"terms":True,"terms_version":"0.1"}); b("POST","/sign-ups/current/email/confirm",{"code":mail(p["email"],r"\b\d{6}\b")}); b("POST","/sign-ups/current/phone/confirm",{"code":mail(f"55{p['phone']}@whatsapp.localhost",r"\b\d{6}\b")})
    b("POST","/workspaces",{"name":"Conta Rui","document_type":"cpf","document":cpf()}); return p,b
pairs=[]; NEW=len(sys.argv)>2
def joiner(k):
    i=0; h=sess(s[("Ana","Bia")[k]]); sent=0
    while time.time()-t0<T:
        i+=1; own=i%2==0; b=B(ip=f"198.18.{random.randrange(256)}.{random.randrange(1,255)}"); n=random.randrange(10**7,10**8)
        p=dict(name="Eva Exemplo",email=f"eva.{n}@example.com",phone=f"119{n}",password=f"Senha-longa-{n}!")
        try:
            time.sleep(.2)
            if rec("signup",lambda:b("POST","/sign-ups",{**p,"terms":True,"terms_version":"0.1"},raw=True))[0]>=300: continue
            e=mail(p["email"],r"\b\d{6}\b"); f=mail(f"55{p['phone']}@whatsapp.localhost",r"\b\d{6}\b")
            rec("confirm",lambda:b("POST","/sign-ups/current/email/confirm",{"code":e},raw=True)); rec("confirm",lambda:b("POST","/sign-ups/current/phone/confirm",{"code":f},raw=True))
            if own: rec("account",lambda:b("POST","/workspaces",{"name":"Conta Eva","document_type":"cpf","document":cpf()},raw=True))
            if rec("invite",lambda:h("POST","/invitations",{"email":p["email"],"role":"broker"},raw=True))[0]!=201: continue
            sent+=1; tok=mail(p["email"],r"#token=(\S+)"); rec("open",lambda:b("POST","/opened-invitation",{"token":tok},raw=True))
            was=b("GET","/me")["workspace"]
            r=rec("accept, has an account" if own else "accept, no account",lambda:b("POST","/opened-invitation/accept",{},raw=True))
            now=b("GET","/me"); moved.append(now["workspace"]!=was if own else now["workspace"] is None)
            if own and sent>=6: b.ws=now["workspace"]["id"]; h=b; sent=0
        except BaseException as x: broke.append((round(time.time()-t0,1),repr(x)[:300]))
moved=[]; broke=[]
ts=[threading.Thread(target=reader,args=(w,)) for w in ("Ana","Bia")]+[threading.Thread(target=writer,args=(w,n)) for w in ("Ana","Bia") for n in (1,2)]+[threading.Thread(target=crosser)]+[threading.Thread(target=joiner,args=(k,)) for k in (0,1)]+[threading.Thread(target=two,args=(k,)) for k in ('tabs','once')]
print("t0",t0,flush=True); [t.start() for t in ts]; [t.join() for t in ts]
json.dump(out,open(D+"/traffic.json","w"))
print("statuses",dict(collections.Counter((k,c) for _,_,k,c,_ in out)))
print("joins",len(moved),"| active account wrong after a join",sum(moved),"| flows that broke",broke[:5])
for k in ("accept, has an account","accept, no account"): c=[(o[0],o[3]) for o in out if o[2]==k]; print(k,"| 409:",[a for a,x in c if x==409][-1:],"last of",sum(x==409 for _,x in c),"| 200:",[a for a,x in c if x==200][:1],"first of",sum(x==200 for _,x in c))
per=[sum(o[2].startswith("accept") and o[3] in (200,409) and a<=o[0]<a+5 for o in out) for a in range(0,int(T),5)]
for k in ("tabs","once"): x=[p for p in pairs if p[0]==k]; print("two invitations,",k,len(x),"| wrong",[p for p in x if not p[1]][:4],"| accounts afterwards",dict(collections.Counter(p[2] for p in x)))
print("accepts per 5s",per)
print("unexpected",[o for o in out if not 200<=o[3]<300 and o[2]!="cross" and not (o[2].startswith(("accept, has","tabs","at once")) and o[3]==409)][:10])
print("5xx or dropped",[o for o in out if o[3]==0 or o[3]>=500][:10])
for a in range(0,int(T),5):
    w=sorted(o[1] for o in out if a<=o[0]<a+5)
    if w: print(f"{a:>3}s requests {len(w):>4} median {w[len(w)//2]*1000:.0f}ms max {w[-1]*1000:.0f}ms")
k={x:[o[3] for o in out if o[2]==x] for x in ("accept, has an account","accept, no account")}
few=min(per)<2 or k["accept, no account"].count(200)<3 or k["accept, has an account"].count(409 if ONE else 200)<3 or (ONE and 200 in k["accept, has an account"]); print("accepted",{x:v.count(200) for x,v in k.items()},"| too few to count" if few else "")
sys.exit(few or not all(p[1] for p in pairs) or min(sum(p[0]==k for p in pairs) for k in ('tabs','once'))<3 or any(o[3]==0 or o[3]>=500 for o in out) or any(moved) or bool(broke) or any(o[2]=="cross" and o[3]<300 for o in out))
