-- SPDX-License-Identifier: Apache-2.0
CREATE TABLE tides (port TEXT NOT NULL, date TEXT NOT NULL, high TEXT, low TEXT, PRIMARY KEY (port, date));
INSERT INTO tides VALUES
  ('Hakodate', '2026-12-10', '04:12', '10:47'),
  ('Hakodate', '2026-12-11', '04:58', '11:31'),
  ('Otaru', '2026-12-10', '03:36', '09:58'),
  ('Otaru', '2026-12-11', '04:20', '10:44'),
  ('Kushiro', '2026-12-10', '02:51', '09:14');
