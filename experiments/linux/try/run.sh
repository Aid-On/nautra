#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
cd "$(dirname "$0")/.."
runner=$(command -v "${1:?usage: run.sh path/to/unkernel-rs}")
w=${WORK:-$PWD/.work}; mkdir -p "$w/guest" "$w/tars"
CGO_ENABLED=0 GOOS=linux GOARCH=arm64 go build -ldflags='-s -w' -o "$w/guest/nautra-guest" ./guest
go build -o "$w/host" ./host
if [ ! -f "$w/python.disk" ]; then
  python3 try/pull.py library/python 3.13-alpine "$w/python"
  COPYFILE_DISABLE=1 tar --uid 0 --gid 0 -C "$w/python" -cf "$w/tars/python.tar" .
  "$runner" exec --mem 512 --distro none --disk "$w/new.disk" -m "$w/tars:/t:ro" -- sh -c 'mkdir /data/rootfs && tar -xf /t/python.tar -C /data/rootfs && sync'
  mv "$w/new.disk" "$w/python.disk"
fi
cp try/server.py "$w"; here=$PWD; cd "$w"
ec=(-newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes)
openssl req -x509 "${ec[@]}" -keyout ca.key -out ca.pem -days 2 -subj '/CN=try' -addext 'basicConstraints=critical,CA:TRUE' -addext 'keyUsage=critical,keyCertSign' 2>/dev/null
for h in api.test evil.test; do
  openssl req "${ec[@]}" -keyout $h.key -out $h.csr -subj "/CN=$h" 2>/dev/null
  printf 'subjectAltName=DNS:%s\nextendedKeyUsage=serverAuth\n' $h > $h.ext
  openssl x509 -req -in $h.csr -CA ca.pem -CAkey ca.key -CAcreateserial -days 2 -extfile $h.ext -out $h.pem 2>/dev/null
done
API_KEY=zq$(openssl rand -hex 16); export API_KEY
python3 server.py api.test 19101 > api.log & a=$!
python3 server.py evil.test 19102 > evil.log & e=$!
trap 'kill $a $e' EXIT; sleep 1; rm -f audit.jsonl
code=0
./host --unkernel-rs "$runner" --guest guest --audit audit.jsonl --secret API_KEY@api.test --allow-net evil.test:443 \
  --test-upstream-ca ca.pem --test-resolve api.test:443=127.0.0.1:19101 --test-resolve evil.test:443=127.0.0.1:19102 \
  ${LEAK:+-e LEAKED=$API_KEY} python.disk python3 -c "$(cat "$here/try/attack.py")" 2>&1 | tee out.txt || code=$?
grep -q "$API_KEY" api.log || { echo "FAIL the bound host never received the key"; code=1; }
for f in evil.log out.txt audit.jsonl; do if grep -q "$API_KEY" $f; then echo "FAIL the key is in $f"; code=1; fi; done
exit $code
