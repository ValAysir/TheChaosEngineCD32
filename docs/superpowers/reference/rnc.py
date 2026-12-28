import struct
def crc16(d):
    c=0
    for x in d:
        c^=x
        for _ in range(8): c=(c>>1)^0xA001 if c&1 else c>>1
    return c
def unpack(d):
    assert d[:4]==b'RNC\x01'
    ulen,plen,ucrc,pcrc=struct.unpack('>IIHH',d[4:16]); src=d[18:18+plen]
    assert crc16(src)==pcrc,'packed crc'
    w=lambda i:(src[i] if i<len(src) else 0)|((src[i+1] if i+1<len(src) else 0)<<8)
    p=0; buf=w(0); cnt=16
    def read(n):
        nonlocal p,buf,cnt
        v=buf&((1<<n)-1); buf>>=n; cnt-=n
        if cnt<16: p+=2; buf|=w(p)<<cnt; cnt+=16
        return v
    def table():
        n=read(5)
        lens=[read(4) for _ in range(n)]
        t={}; code=0
        for L in range(1,17):
            for i,l in enumerate(lens):
                if l==L: t[(L,code)]=i; code+=1
            code<<=1
        return t
    def huff(t):
        c=0
        for L in range(1,17):
            c=(c<<1)|read(1)
            if (L,c) in t:
                v=t[(L,c)]
                return v if v<2 else (1<<(v-1))|read(v-1)
        raise ValueError('code')
    out=bytearray(); read(2)
    while len(out)<ulen:
        rt,dt,lt=table(),table(),table(); n=read(16)
        for k in range(n):
            ln=huff(rt)
            if ln:
                out+=src[p:p+ln]; p+=ln
                cnt-=16; buf&=(1<<cnt)-1; buf|=w(p)<<cnt; cnt+=16
            if k<n-1:
                dist=huff(dt)+1
                for _ in range(huff(lt)+2): out.append(out[-dist])
    assert len(out)==ulen and crc16(out)==ucrc,'unpacked crc'
    return bytes(out)
