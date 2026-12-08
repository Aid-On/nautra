-- SPDX-License-Identifier: Apache-2.0
-- wrk: every request is a POST of the file named by $BODY.
local f = assert(io.open(os.getenv("BODY"), "rb"))
wrk.method = "POST"
wrk.body = f:read("*a")
wrk.headers["Content-Type"] = "application/octet-stream"
f:close()
