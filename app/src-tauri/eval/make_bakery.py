"""Build the AI evaluation set for the example bakery file. Answers come from pandas, not the engine."""
import json,sys,pandas as pd
d=pd.read_csv(sys.argv[1],parse_dates=['date']); d=d[d.status!='Refunded']; d['sales']=d.qty*d.price
def total(f,t,**flt):
    x=d[(d.date>=f)&(d.date<=t)]
    for c,v in flt.items(): x=x[x[c].isin(v if isinstance(v,list) else [v])]
    return round(float(x.sales.sum()),2)
def split(f,t,by,**flt):
    x=d[(d.date>=f)&(d.date<=t)]
    for c,v in flt.items(): x=x[x[c].isin(v if isinstance(v,list) else [v])]
    return {k:round(float(v),2) for k,v in x.groupby(by).sales.sum().items()}
W=('2026-06-29','2026-07-05'); P=('2026-06-22','2026-06-28')
Q=[
 ("What were total sales in the week of 29 June 2026?", dict(total=total(*W))),
 ("How much did we sell in March 2026?", dict(total=total('2026-03-01','2026-03-31'))),
 ("Sales between 1 and 14 February 2026?", dict(total=total('2026-02-01','2026-02-14'))),
 ("How much sourdough did we sell in May 2026?", dict(total=total('2026-05-01','2026-05-31',product='Sourdough'))),
 ("What did the Riverside store take in April 2026?", dict(total=total('2026-04-01','2026-04-30',store='Riverside'))),
 ("Break down sales by store for June 2026", dict(split=split('2026-06-01','2026-06-30','store'))),
 ("Which product sold most in the week of 29 June 2026?", dict(split=split(*W,'product'))),
 ("Croissant and baguette sales together in January 2026?", dict(total=total('2026-01-01','2026-01-31',product=['Croissant','Baguette']))),
 ("Sales by product at Old Town in March 2026", dict(split=split('2026-03-01','2026-03-31','product',store='Old Town'))),
 ("Total sales in the first quarter of 2026", dict(total=total('2026-01-01','2026-03-31'))),
 ("How did the week of 29 June 2026 compare with the week before?", dict(total=total(*W),previous=total(*P))),
 ("Rye loaf sales in the week of 22 June 2026", dict(total=total(*P,product='Rye loaf'))),
 ("How much did each store sell in total in 2026 so far?", dict(split=split('2026-01-01','2026-12-31','store'))),
 ("What were sales on 15 April 2026?", dict(total=total('2026-04-15','2026-04-15'))),
 ("Cinnamon bun sales by store in June 2026", dict(split=split('2026-06-01','2026-06-30','store',product='Cinnamon bun'))),
 ("Show me the customer names who bought the most", dict(refuse=True)),
]
print(json.dumps(dict(file="Example bakery.csv",note="Expected numbers are sales (qty x price) with Refunded rows left out, computed with pandas.",
  questions=[dict(question=q,expected=e) for q,e in Q]),indent=1))
