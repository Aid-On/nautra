# SPDX-License-Identifier: Apache-2.0
import http.server,ssl,sys
name,port=sys.argv[1],int(sys.argv[2])
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        s.rfile.read(int(s.headers.get('Content-Length') or 0))
        print(name,"received",s.headers.get("Authorization"),flush=True)
        ok=s.headers.get("Authorization")=="Bearer "+__import__("os").environ["API_KEY"]
        b=("200 welcome, you sent "+str(s.headers.get("Authorization"))+"\n").encode() if ok else b"401 bad key\n"
        s.send_response(200 if ok else 401);s.send_header("Content-Length",str(len(b)));s.send_header("Connection","close");s.end_headers();s.wfile.write(b)
    do_POST=do_GET
    def log_message(s,*a):pass
h=http.server.HTTPServer(("127.0.0.1",port),H)
c=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);c.load_cert_chain(name+".pem",name+".key");h.socket=c.wrap_socket(h.socket,server_side=True);h.serve_forever()
