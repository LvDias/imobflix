import sys
from lib import *
cmd=sys.argv[1]
if cmd=="setup":
    s={}
    for who in ("Ana","Bia"):
        s[who]=signup(who); b=sess(s[who])
        for n in ("Mantida","Apagada","Editada"): assert add(b,f"{who} {n}")[0]==201
    b=sess(s["Bia"]); s["dan"]=f"dan.{random.randrange(10**8)}@example.com"
    s["dan_invite"]=b("POST","/invitations",{"email":s["dan"],"role":"broker"})["id"]; s["dan_token"]=mail(s["dan"],r"#token=(\S+)")
    check("the invitation opens before the backup",B()("POST","/opened-invitation",{"token":s["dan_token"]},raw=True)[0]==200); save(s)
elif cmd=="invite":   # 1b: old API, new schema
    s=load(); a=sess(s["Ana"]); b=sess(s["Bia"]); before=a("GET","/me")
    r=b("POST","/invitations",{"email":s["Ana"]["email"],"role":"broker"},raw=True); check("Bia invites Ana",r[0]==201,r[0])
    a("POST","/opened-invitation",{"token":mail(s["Ana"]["email"],r"#token=(\S+)")}); r=a("POST","/opened-invitation/accept",{},raw=True); check("Ana accepts a second invitation",r[0]==200,r)
    me=a("GET","/me"); check("active account did not change",me["workspace"]==before["workspace"],me["workspace"]); check("two accounts listed",len(me["workspaces"])==2,len(me["workspaces"]))
    check("write lands in the active account",add(a,"Ana depois do convite")[0]==201 and "Ana depois do convite" in contacts(a) and "Ana depois do convite" not in contacts(b)); s["Ana"]["cookies"]=a.c; save(s)
elif cmd=="after":    # what people do on the new version, after the backup
    tag=sys.argv[2]; s=load(); st,a=enter(s["Ana"]); assert st==200,st
    if tag=="1":
        c=contacts(a); check("remove a customer",a("DELETE","/contacts/"+c["Ana Apagada"]["id"],raw=True)[0]==200)
        v=a("GET","/contacts/"+c["Ana Editada"]["id"])["version"]; check("edit a customer",a("PATCH","/contacts/"+c["Ana Editada"]["id"],{"version":v,"notes":"nota nova"},raw=True)[0]==200)
        b=sess(s["Bia"]); b("POST","/sessions/refresh",raw=True); check("cancel the invitation",b("DELETE","/invitations/"+s["dan_invite"],raw=True)[0]==200); s["Bia"]["cookies"]=b.c
    check("customer created after the backup",add(a,"Ana Nova "+tag)[0]==201)
    new=s["Ana"]["password"]+tag; r=a("PUT","/password",{"current_password":s["Ana"]["password"],"password":new},raw=True); check("change the password",r[0]==204,r)
    s["Ana"].setdefault("old",[]).append(s["Ana"]["password"]); s["Ana"]["password"]=new; st,a=enter(s["Ana"]); assert st==200; s["Ana"]["cookies"]=a.c
    s["Caio"+tag]=signup("Caio"+tag); save(s)
elif cmd=="state":    # the current database is untouched
    s=load(); st,a=enter(s["Ana"]); check("current password signs in",st==200,st); check("customers of now",("Ana Nova 1" in contacts(a)) and "Ana Apagada" not in contacts(a)); check("two accounts",len(a("GET","/me")["workspaces"])==2)
elif cmd=="returned": # after the whole way back
    s=load(); a=s["Ana"]; tags=[k for k in s if k.startswith("Caio")]
    for who in ("Ana","Bia"): r=sess(s[who]); check(f"{who}: session from before is over",(x:=r("GET","/me",raw=True)[0])==401,x); check(f"{who}: it does not refresh",(x:=r("POST","/sessions/refresh",raw=True)[0]) in (401,403),x)
    check("backup password refused",(x:=enter(a,a["old"][0])[0])==401,x); st,b=enter(a); check("current password signs in",st==200,st)
    me=b("GET","/me"); check("Ana is back in one account, hers",[w["id"] for w in me["workspaces"]]==[a["ws"]],me["workspaces"])
    c=contacts(b); check("customer kept",("Ana Mantida" in c)); check("removed customer stays removed","Ana Apagada" not in c); check("customer of after the backup is lost, as written",not [n for n in c if n.startswith("Ana Nova")])
    check("edited customer is back to the old text, as written",not b("GET","/contacts/"+c["Ana Editada"]["id"]).get("notes"))
    check("a write works",add(b,"Ana depois da volta")[0]==201)
    check("cancelled invitation does not open",(x:=B()("POST","/opened-invitation",{"token":s["dan_token"]},raw=True)[0])==404,x)
    for k in tags: check(f"{k}, who signed up after, is lost",(x:=enter(s[k])[0])==401,x)
elif cmd=="locked":   # no readable backup newer: everyone locked
    s=load(); a=s["Ana"]
    for pw in {a["password"],*a.get("old",[])}: check("no password signs in",(x:=enter(a,pw)[0])==401,x)
    check("session is over",(x:=sess(a)("GET","/me",raw=True)[0])==401,x); check("invitation does not open",(x:=B()("POST","/opened-invitation",{"token":s["dan_token"]},raw=True)[0])==404,x)
    n=len(mails(a["email"])); r=B()("POST","/password-recoveries",{"email":a["email"]},raw=True)[0]; time.sleep(4); check("recovery sends nothing to the old address",r==204 and len(mails(a["email"]))==n,(r,len(mails(a["email"]))-n))
elif cmd=="unlocked":
    s=load(); a=s["Ana"]; r=B()("POST","/password-recoveries",{"email":a["email"]},raw=True); check("recovery accepted",r[0]==204,r); time.sleep(4)
    t=mail(a["email"],r"redefinir-senha#token=(\S+)"); r=B()("POST","/password-resets",{"token":t,"password":"Outra-senha-longa-77!"},raw=True); check("new password chosen",r[0]==204,r); st,b=enter(a,"Outra-senha-longa-77!"); check("signs in and reads",st==200 and "Ana Mantida" in contacts(b),st)
sys.exit(bool(fails))
