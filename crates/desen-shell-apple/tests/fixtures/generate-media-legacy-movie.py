"""Reproduce the exact original fixture or repair its QuickTime handler atoms.
DATA ONLY: no native decoder or manufactured test result. Always explicit output.
"""
from pathlib import Path
import argparse,hashlib,struct
OLD_SHA='a83fa4126fe1936d26d416665c16e77d5a257ebbb5c0191c828bd12d00d0f0ba'
COLORS=[(255,0,0),(0,255,0),(0,0,255),(255,255,255),(0,0,0)]
WIDTH=HEIGHT=4
SCALE=1000
DELTA=100

def atom(kind,data):return struct.pack('>I4s',len(data)+8,kind)+data
def u32(*values):return struct.pack('>'+'I'*len(values),*values)
def u16(*values):return struct.pack('>'+'H'*len(values),*values)
def pstr(text):
    raw=text.encode('ascii');assert len(raw)<=255;return bytes([len(raw)])+raw
def handler(component,subtype,name):
    return atom(b'hdlr',u32(0)+component+subtype+bytes(12)+pstr(name))
def movie(canonical):
    count=len(COLORS);duration=count*DELTA
    ftyp=atom(b'ftyp',b'qt  '+u32(0)+b'qt  ')
    rgb=b''.join(bytes(color)*(WIDTH*HEIGHT)for color in COLORS)
    mdat=atom(b'mdat',rgb)
    matrix=u32(0x10000,0,0,0,0x10000,0,0,0,0x40000000)
    mvhd=atom(b'mvhd',u32(0,0,0,SCALE,duration,0x10000)+u16(0x100)+bytes(10)+matrix+bytes(24)+u32(2))
    tkhd=atom(b'tkhd',u32(7,0,0,1,0,duration)+bytes(8)+u16(0,0,0,0)+matrix+u32(WIDTH<<16,HEIGHT<<16))
    mdhd=atom(b'mdhd',u32(0,0,0,SCALE,duration)+u16(0,0))
    media_handler=(handler(b'mhlr',b'vide','Video')if canonical else atom(b'hdlr',u32(0,0)+b'vide'+bytes(12)+b'Video\0'))
    vmhd=atom(b'vmhd',u32(1)+u16(0,0,0,0))
    # Same self-contained URL data reference, not an external filename/URL.
    dinf=atom(b'dinf',atom(b'dref',u32(0,1)+atom(b'url ',u32(1))))
    description=atom(b'raw ',bytes(6)+u16(1,0,0)+b'appl'+u32(0,512)+u16(WIDTH,HEIGHT)+u32(72<<16,72<<16,0)+u16(1)+pstr('Raw')+bytes(28)+u16(24,0xffff))
    stsd=atom(b'stsd',u32(0,1)+description)
    stts=atom(b'stts',u32(0,1,count,DELTA))
    stsc=atom(b'stsc',u32(0,1,1,count,1))
    stsz=atom(b'stsz',u32(0,WIDTH*HEIGHT*3,count))
    stco=atom(b'stco',u32(0,1,len(ftyp)+8))
    stbl=atom(b'stbl',stsd+stts+stsc+stsz+stco)
    # QuickTime minf requires a data handler before data information. The
    # subtype matches the existing self-contained `url ` data reference.
    data_handler=handler(b'dhlr',b'url ','Data Handler')if canonical else b''
    minf=atom(b'minf',vmhd+data_handler+dinf+stbl)
    mdia=atom(b'mdia',mdhd+media_handler+minf)
    return ftyp+mdat+atom(b'moov',mvhd+atom(b'trak',tkhd+mdia))
def main():
    p=argparse.ArgumentParser();p.add_argument('--mode',choices=['legacy','canonical'],required=True);p.add_argument('--out',type=Path,required=True);p.add_argument('--verify-original',type=Path);a=p.parse_args()
    old=movie(False);assert hashlib.sha256(old).hexdigest()==OLD_SHA,'Generator must reproduce exact historical original.'
    if a.verify_original:assert a.verify_original.read_bytes()==old,'Wrong original fixture bytes.'
    assert not a.out.exists(),'New output required; root applies to source only after review.'
    data=movie(a.mode=='canonical');a.out.write_bytes(data);print(a.mode,len(data),hashlib.sha256(data).hexdigest())
if __name__=='__main__':main()
