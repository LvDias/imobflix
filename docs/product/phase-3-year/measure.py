import http.client,json,os,random,re,subprocess,time,uuid
PORT=int(os.environ.get('E2E_STACK_PORT','3400')); DB=os.environ.get('POSTGRES_CONTAINER','imobflix-e2e-postgres-1')
WEB=f'http://localhost:{PORT}'; jar={}
con=http.client.HTTPConnection('127.0.0.1',PORT+1); mail=http.client.HTTPConnection('127.0.0.1',PORT+5)
def call(m,p,b=None):
    h={'Origin':WEB,'Content-Type':'application/json'}
    if jar: h['Cookie']='; '.join(f'{k}={v}' for k,v in jar.items())
    con.request(m,'/api'+p,json.dumps(b) if b is not None else None,h); r=con.getresponse(); t=r.read()
    for c in r.headers.get_all('Set-Cookie') or []:
        k,v=c.split(';')[0].split('=',1); jar[k]=v
    return r.status,t
def ok(m,p,b=None):
    s,t=call(m,p,b); assert s<300,(m,p,s,t[:300]); return json.loads(t)['data'] if t and b'"data"' in t[:20] else t
def code(to):
    for _ in range(60):
        mail.request('GET','/api/v1/search?query=to%3A%22'+to.replace('@','%40')+'%22'); f=json.loads(mail.getresponse().read())['messages']
        if f:
            mail.request('GET','/api/v1/message/'+f[0]['ID']); return re.search(r'\b\d{6}\b',json.loads(mail.getresponse().read())['Text']).group(0)
        time.sleep(.5)
    raise SystemExit('no mail '+to)
n=random.randrange(10**7,10**8); email=f'ana.{n}@example.com'; phone=f'119{n}'
terms=re.search(r'number:\s*"([^"]+)"',open(os.path.dirname(os.path.abspath(__file__))+'/../../../frontend/lib/legal.ts').read()).group(1)
d=[random.randrange(10) for _ in range(9)]; d[0]=(d[1]+1)%10
for L in (9,10): d.append(sum(x*(L+1-i) for i,x in enumerate(d[:L]))*10%11%10)
ok('POST','/sign-ups',dict(name=f'Ana Exemplo {n}',email=email,phone=phone,password=f'Senha-longa-{n}!',terms=True,terms_version=terms))
ok('POST','/sign-ups/current/email/confirm',{'code':code(email)}); ok('POST','/sign-ups/current/phone/confirm',{'code':code(f'55{phone}@whatsapp.localhost')})
ok('POST','/workspaces',dict(name=f'Imoveis {n}',document_type='cpf',document=''.join(map(str,d))))
book=ok('POST','/finance/books',dict(action_id=str(uuid.uuid4()),name='Empresa',kind='business',left_out_categories=[]))['id']
sql=f"""INSERT INTO finance.entries (id,workspace_id,book_id,entry_group,category_id,entry_date,description,payment_method,amount_cents,status,frequency,origin,version)
SELECT gen_random_uuid(),c.workspace_id,c.book_id,c.entry_group,c.id,date '2025-01-01'+(n%365)::int,'Lancamento inventado '||n,'pix',1000+n,CASE WHEN n%10=0 THEN 'pending' ELSE 'settled' END,'once','manual',1
FROM generate_series(1,20000) n JOIN (SELECT *,row_number() OVER (ORDER BY id)-1 AS k,count(*) OVER () AS total FROM finance.categories WHERE book_id='{book}') c ON c.k=n%c.total;"""
print(subprocess.run(['docker','exec',DB,'psql','-U','imobflix','-d','imobflix','-v','ON_ERROR_STOP=1','-c',sql],capture_output=True,text=True,check=True).stdout.strip())
b=f'/finance/books/{book}'
def measure(name,path,rounds=100):
    ts=[]
    for _ in range(rounds):
        t=time.perf_counter(); s,body=call('GET',b+path); ts.append((time.perf_counter()-t)*1000); assert s==200,(s,body[:300])
    ts.sort(); print(f'{name:22} p50 {ts[rounds//2-1]:6.1f}  p95 {ts[int(rounds*.95)-1]:6.1f}  max {ts[-1]:6.1f} ms')
s,body=call('GET',b+'/entries?year=2025'); print('listed',json.loads(body)['meta'])
print('load before',os.getloadavg())
for name,path in [('summary','/summary?year=2025&month=12'),('cash flow','/cash-flow?year=2025'),('list, first page','/entries?year=2025&per_page=100'),('list, last page','/entries?year=2025&per_page=100&page=200'),('list, text search','/entries?year=2025&text=19999')]: measure(name,path)
print('load after',os.getloadavg())
