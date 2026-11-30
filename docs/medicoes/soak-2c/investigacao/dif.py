import csv,sys
f,a,b=sys.argv[1:4]
d={}
for r in csv.DictReader(open(f,encoding='utf-8-sig')):
    d.setdefault(r['rotulo'],{})[r['tipo']]=float(r['residente_mb'])
A,B=d[a],d[b]
x=sorted(((B.get(k,0)-A.get(k,0),k) for k in set(A)|set(B)),reverse=True)
print(f,a,'->',b,'total %+.2f'%sum(v for v,_ in x))
for v,k in x[:12]:
    if v>=.05: print('   %+.2f %s'%(v,k))
