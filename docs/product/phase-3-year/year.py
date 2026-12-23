import csv,re,sys,calendar
from pathlib import Path
from decimal import Decimal as D, ROUND_HALF_UP, ROUND_DOWN, getcontext
from datetime import date,timedelta
from collections import defaultdict
getcontext().prec=60
B=str(Path(__file__).resolve().parent)+'/'
R=list(csv.DictReader(open(B+'entries.csv')))
T=date(2026,1,15)
for r in R: r['d']=date.fromisoformat(r['date']); r['c']=int(r['amount_cents'])
doc=open(B+'README.md').read()
def tables(sec):
    s=doc.split('\n## '+sec)[1].split('\n## ')[0]; out=[];cur=[]
    for l in s.split('\n')+['']:
        if l.startswith('|'): cur.append([c.strip() for c in l.strip('|').split('|')])
        elif cur: out.append(cur[2:]);cur=[]
    return out
def cents(s): return int(s.replace('.','').replace(',',''))
def fmt(c):
    n=abs(c); return ('-' if c<0 else '')+f"{n//100:,}".replace(',','.')+f",{n%100:02d}"
ok=bad=0
def eq(name,got,exp):
    global ok,bad
    if got==exp: ok+=1
    else: bad+=1; print('DIFF',name,got,exp)
G=['income','expense','investment','contribution','withdrawal']
OPEN={'business':250000,'personal':-35000}
def table(book,sts):
    acc=OPEN[book]; rows={}; tot=[0]*7
    for m in range(1,13):
        g=[sum(r['c'] for r in R if r['book']==book and r['group']==x and r['status'] in sts and (r['d'].year,r['d'].month)==(2025,m)) for x in G]
        res=g[0]-g[1]; bal=res-g[2]+g[3]-g[4]; acc+=bal
        tot=[a+b for a,b in zip(tot,g+[res,bal])]; rows[f'{m:02d}']=[fmt(x) for x in g+[res,bal,acc]]
    rows['Year']=[fmt(x) for x in tot+[acc]]; return rows
C=('settled','pending')
cnt={b:table(b,C) for b in OPEN}; stl={b:table(b,('settled',)) for b in OPEN}
for i,b in enumerate(OPEN):
    t=tables('Rules 1 to 6')[i]; eq('rows',len(t),13)
    for row in t: eq((b,row[0]),cnt[b][row[0]],row[1:])
listed={('business' if r[0]=='PJ' else 'personal',r[1]):r[2:] for r in tables('The settled part')[0]}
for b in OPEN:
    for m in stl[b]: eq(('settled',b,m),stl[b][m],listed.get((b,m),cnt[b][m]))
cat=defaultdict(int); pt=dict(income='Receita',expense='Gasto',investment='Investimento',contribution='Aporte',withdrawal='Retirada')
for r in R:
    if r['status']!='cancelled': cat[('PJ' if r['book']=='business' else 'PF',pt[r['group']],r['category'])]+=r['c']
eq('categories',{k:fmt(v) for k,v in cat.items()},{tuple(r[:3]):r[3] for r in tables('By category')[0]})
def last(y,m): return calendar.monthrange(y,m)[1]
def day(y,m,d): return date(y,m,min(d,last(y,m)))
def nxt(y,m,k=1): m0=y*12+m-1+k; return m0//12,m0%12+1
cards={r[0]:(cents(r[1]),int(r[2]),int(r[3])) for r in tables('Rule 7')[0]}
inv=defaultdict(list)
for r in R:
    if r['card'] and r['status']!='cancelled':
        _,cl,du=cards[r['card']]; y,m=r['d'].year,r['d'].month
        while day(y,m,cl)<r['d']: y,m=nxt(y,m)
        c=day(y,m,cl); y2,m2=c.year,c.month
        while day(y2,m2,du)<=c: y2,m2=nxt(y2,m2)
        inv[(r['card'],c,day(y2,m2,du))].append(r)
shown={(r[0],r[1]):(r[3],r[4]) for r in tables('Rule 7')[1]}; seen=0
for (card,c,due),es in inv.items():
    k=(card,f'{due.month:02d}/{due.year}'); pend=[e for e in es if e['status']=='pending']
    st='Aberta' if T<=c else 'Paga' if not pend else 'Atrasada' if due<T else 'Fechada'
    if k in shown: seen+=1; eq(k,(fmt(sum(e['c'] for e in es)),st),shown[k])
    else: eq(k,st,'Paga')
eq('invoices',seen,5)
for card,(lim,_,_) in cards.items():
    u=sum(r['c'] for r in R if r['card']==card and r['status']=='pending'); print(card,'used',fmt(u),'available',fmt(lim-u)); eq(card,f'{card}: used {fmt(u)}, available {fmt(lim-u)}' in doc,True)
def spent(c,m,b): return sum(r['c'] for r in R if r['category']==c and r['book']==b and r['status']!='cancelled' and (r['d'].year,r['d'].month)==(2025,m))
def pct(a,b): return str((D(a)*100/D(b)).quantize(D('0.1'),ROUND_DOWN)).replace('.',',')+'%'
for c,mm,sp,p,st in tables('Rule 8')[0]:
    m=int(mm[:2]); lim={'Marketing':125000,'Administrativo':65000}.get(c,260000 if m==12 else 250000); s=spent(c,m,'personal' if c=='Essencial' else 'business')
    state='Dentro da meta' if s*100<lim*80 else 'Atenção' if s<=lim else 'Estourou, by '+fmt(s-lim)
    eq((c,mm),[fmt(s),pct(s,lim),state],[sp,p,st])
def up(a,b): return -(-a//b)
for b,(n,ex,av,goal,cur,p) in zip(OPEN,tables('Rule 9')[0]):
    e=sum(r['c'] for r in R if r['book']==b and r['group']=='expense' and r['status']!='cancelled')
    s=sum(r['c'] for r in R if r['book']==b and r['category']=='Baixo risco' and r['status']=='settled' and r['d']<=T)
    g=up(e*6,12); eq((n,'reserve'),[fmt(e),fmt(int((D(e)/12).quantize(D(1),ROUND_HALF_UP))),fmt(g),fmt(s),pct(s,g)],[ex,av,goal,cur,p])
def rnd(x): return int(x.quantize(D(1),ROUND_HALF_UP))
loans=0
for n,a,k,r,o in tables('Rule 10')[0]:
    i=D(0) if r=='none' else D(r[:-1].replace(',','.'))/100; v=rnd(sum(D(cents(a))/(1+i)**j for j in range(1,int(k)+1))); loans+=v; eq(n,fmt(v),o)
debts=[(n,cents(b),D(r[:-1].replace(',','.')),cents(p)) for n,b,r,p in tables('Rule 11')[0]]
def plan(ds,extra):
    ds=sorted(ds,key=lambda d:(-d[2],d[1])); bal={d[0]:d[1] for d in ds}; it=defaultdict(int); end={}; hist=[]
    for m in range(1,601):
        left=extra
        for n,_,r,p in ds:
            i=rnd(D(bal[n])*r/100); bal[n]+=i; it[n]+=i
        for n,_,r,p in ds:
            x=min(p,bal[n]); bal[n]-=x; left+=p-x
        for n,*_ in ds:
            x=min(left,bal[n]); bal[n]-=x; left-=x
            if bal[n]==0 and n not in end: end[n]=m
        hist.append(dict(bal))
        if not any(bal.values()): return [d[0] for d in ds],m,end,dict(it),hist
    return None
base=plan(debts,0); eq('order',base[0],['C','A','B'])
for x,term,ends,c,a,b,t,sv in tables('Rule 11')[1]:
    o,m,e,i,_=plan(debts,cents(x)); tot=sum(i.values()); s=sum(base[3].values())-tot
    eq(('plan',x),[f'{m} months',', '.join(f'{n} {e[n]}' for n in o),fmt(i['C']),fmt(i['A']),fmt(i['B']),fmt(tot),fmt(s)+(f' and {base[1]-m} months' if s else '')],[term,ends,c,a,b,t,sv])
eq('month 1',[fmt(base[4][0][n]) for n in 'CAB'],['868,75','3.000,00','1.678,20']); eq('month 2',[fmt(base[4][1][n]) for n in 'CAB'],['777,34','2.775,00','1.544,34'])
eq('never',plan([('x',100000,D(15),15000)],0),None); p=plan([('x',100000,D(15),15000)],5000); eq('extra 50',(p[1],fmt(p[3]['x'])),(10,'984,83'))
for b,row,assets,l,cd in zip(OPEN,tables('Rule 12')[0],[1200000,47850000],[0,loans],[0,sum(d[1] for d in debts)]):
    iv=sum(r['c'] for r in R if r['book']==b and r['group']=='investment' and r['status']=='settled' and r['d']<=T)
    eq((b,'worth'),[row[1].split(' (')[0],row[2],row[3],row[4],row[5]],[fmt(assets),fmt(iv),fmt(l),fmt(cd),fmt(assets+iv-l-cd)])
def dt(s): d,m,y=map(int,s.split('/')); return date(y,m,d)
br=lambda d:d.strftime('%d/%m/%Y')
for n,fr,nd,dd,am,pu,nx,nn,lc,lt,st in tables('Recurring')[0]:
    nd,dd=int(nd),int(dd); p=dt(pu); ref=T; e=re.search(r'ended on (.*)\)',n)
    if e: ref=dt(e.group(1))
    step=12 if fr.startswith('yearly') else 1; y,m=(p.year-1,1) if step==12 else nxt(p.year,p.month,-1)
    dues=[]
    while len(dues)<40:
        d=day(y,m,dd)
        if d>p: dues.append(d)
        y,m=nxt(y,m,step)
    late=sum(d<ref for d in dues); d=dues[0]; y,m=(d.year,d.month) if nd<=dd else nxt(d.year,d.month,-1); no=day(y,m,nd)
    if e: eq(n,[f'{late} at the end',fmt(late*cents(am))+' at the end'],[lc,lt])
    else: eq(n,[br(d),br(no),str(late),fmt(late*cents(am)),'Atrasado' if d<T else 'Avisar' if no<=T else 'Em dia'],[nx,nn,lc,lt,st.split(' (')[0]])
pf={r['link'] for r in R if r['book']=='personal' and r['link']}
for (n,t,p,u),g in zip(tables('Reconciliation')[0],['withdrawal','contribution']):
    x=[r for r in R if r['book']=='business' and r['group']==g and r['status']!='cancelled']; a=sum(r['c'] for r in x); q=sum(r['c'] for r in x if r['link'] in pf)
    eq(n,[fmt(a),fmt(q),fmt(a-q)],[t,p,u])
spec=open(B+'../phase-3.md').read().split('\n95. ')[1].split('\n## ')[0]
def spec_table(head):
    rows=spec.split(head)[1].split('\n\n')[0].strip().split('\n')[2:]
    return [[c.strip() for c in l.strip().strip('|').split('|')] for l in rows]
E=[(dt(d),g.split(' ')[0],r,cents(a),st) for d,g,r,a,st in spec_table('these entries:\n\n')]
eq('redemption entries',len(E),7)
acc={'counted':0,'settled':0}; lines={}
for m in (11,12):
    for part in acc:
        x=[e for e in E if e[0].month==m and (part=='counted' or e[4]=='Efetivado')]
        g=lambda n:sum(e[3] for e in x if e[1]==n)
        res=g('Receita'); bal=res-g('Investimento')+g('Resgate'); acc[part]+=bal
        lines[(m,part)]=[fmt(v) for v in (g('Receita'),g('Investimento'),g('Resgate'),res,bal,acc[part])]
eq('redemption 11 settled',lines[(11,'settled')],lines[(11,'counted')])
for row in spec_table('Aguardando |\n\n'):
    m=int(row[0][:2]); part='settled' if 'settled' in row[0] else 'counted'
    eq(('redemption',row[0]),lines[(m,part)],row[1:])
def left(risk): return sum(e[3]*(1 if e[1]=='Investimento' else -1) for e in E if e[2]==risk and e[4]=='Efetivado' and e[0]<=T)
low,high=max(left('Baixo'),0),max(left('Alto'),0)
eq('redemption totals',f'Baixo {fmt(low)} and Alto {fmt(high)}. Current reserve {fmt(low)} and net worth {fmt(low+high)} (not {fmt(max(left("Baixo")+left("Alto"),0))},' in spec,True)
print('checks ok',ok,'different',bad)
sys.exit(bool(bad))
