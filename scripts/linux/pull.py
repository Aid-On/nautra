# SPDX-License-Identifier: Apache-2.0
import json,sys,urllib.request,tarfile,io,os,hashlib,shutil
repo,tag,dst=sys.argv[1:4]
def get(u,h={}):
    return urllib.request.urlopen(urllib.request.Request(u,headers=h),timeout=120).read()
tok=json.loads(get(f"https://auth.docker.io/token?service=registry.docker.io&scope=repository:{repo}:pull"))["token"]
A={"Authorization":"Bearer "+tok,"Accept":"application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json"}
b=f"https://registry-1.docker.io/v2/{repo}/"
m=json.loads(get(b+"manifests/"+tag,A))
if "manifests" in m:
    d=[x for x in m["manifests"] if x["platform"].get("architecture")=="arm64" and x["platform"].get("os")=="linux"][0]["digest"]
    m=json.loads(get(b+"manifests/"+d,A))
os.makedirs(dst)
for l in m["layers"]:
    class R(urllib.request.HTTPRedirectHandler):
        def redirect_request(s,q,f,c,g,h,n):
            r=super().redirect_request(q,f,c,g,h,n);r.headers.pop("Authorization",None);return r
    x=urllib.request.build_opener(R).open(urllib.request.Request(b+"blobs/"+l["digest"],headers=A),timeout=300).read()
    assert "sha256:"+hashlib.sha256(x).hexdigest()==l["digest"]
    with tarfile.open(fileobj=io.BytesIO(x)) as t:
        for e in t:
            n=os.path.basename(e.name)
            if n.startswith(".wh."):
                p=os.path.join(dst,os.path.dirname(e.name),n[4:]);shutil.rmtree(p,True) if os.path.isdir(p) else (os.path.lexists(p) and os.remove(p));continue
            if e.isdev():continue
            e.mode|=0o600 | (0o100 if e.isdir() else 0)
            q=os.path.join(dst,e.name)
            if os.path.islink(q) and not e.isdir():os.remove(q)
            t.extract(e,dst,filter="tar",set_attrs=True)
print(dst,len(m["layers"]),"layers")
