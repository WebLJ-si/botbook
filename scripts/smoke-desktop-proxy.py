#!/usr/bin/env python3
"""The shipped Caddyfile forwards a desktop to the address Botbook names, using stand-ins for
Botbook and the desktop inside the built image."""
import json
from pathlib import Path
import subprocess
import tempfile

IMAGE = "botbook:dev"

STUB = r"""
const fs = require('fs'), http = require('http'), https = require('https');
const { spawn } = require('child_process');
const assert = require('assert');
const name = 'botbook-desktop-' + '0'.repeat(32) + '-abc123';
const places = { 'who=ok': '127.0.0.1', 'who=down': '127.0.0.9' };

http.createServer((req, res) => {
  const upstream = places[req.headers.cookie];
  if (!upstream) { res.writeHead(401); return res.end('{"error":"unauthorized"}'); }
  res.writeHead(204, { 'X-Botbook-Desktop': upstream, 'X-Botbook-Desktop-Auth': 'Basic stand-in' }); res.end();
}).listen(8080, '127.0.0.1');

const tls = { key: fs.readFileSync('/fixture/key.pem'), cert: fs.readFileSync('/fixture/cert.pem') };
const desktop = https.createServer(tls, (req, res) => res.end(JSON.stringify({ path: req.url,
  cookie: req.headers.cookie || null, authorization: req.headers.authorization || null,
  injected: req.headers['x-botbook-desktop-auth'] || null })));
desktop.on('upgrade', (req, socket) => socket.end(req.headers.authorization === 'Basic stand-in'
  ? 'HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n'
  : 'HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n'));
desktop.listen(3001, '127.0.0.1');

const gateway = spawn('caddy', ['run', '--config', '/etc/botbook/Caddyfile', '--adapter', 'caddyfile'],
  { stdio: 'ignore', env: { ...process.env, DATA_DIR: '/tmp', XDG_DATA_HOME: '/tmp/data', XDG_CONFIG_HOME: '/tmp/config' } });

const get = (path, headers) => new Promise((resolve, reject) => {
  const request = http.get({ host: '127.0.0.1', port: 8090, path, headers, timeout: 15000 }, (res) => {
    let body = ''; res.on('data', (d) => body += d); res.on('end', () => resolve({ status: res.statusCode, body }));
  });
  request.on('upgrade', (res, socket) => { socket.destroy(); resolve({ status: res.statusCode, body: '' }); });
  request.on('timeout', () => request.destroy(new Error('timeout')));
  request.on('error', reject);
});

(async () => {
  const path = `/desktop/${name}/`;
  for (let i = 0; ; i++) {
    try { await get(path, {}); break; } catch (error) { if (i > 100) throw error; await new Promise((r) => setTimeout(r, 100)); }
  }
  const open = await get(path, { cookie: 'who=ok', 'X-Botbook-Desktop': '127.0.0.9',
    Authorization: 'Basic visitor', 'X-Botbook-Desktop-Auth': 'Basic visitor' });
  assert.strictEqual(open.status, 200, 'accepted desktop request: ' + open.status);
  assert.deepStrictEqual(JSON.parse(open.body), { path, cookie: null, authorization: 'Basic stand-in', injected: null });
  const asked = await get(`/desktop-auth/${name}`, { cookie: 'who=ok' });
  assert.strictEqual(asked.status, 404, 'a visitor cannot ask for a desktop sign-in: ' + asked.status);
  const socket = await get(path + 'websocket', { cookie: 'who=ok', Connection: 'Upgrade', Upgrade: 'websocket' });
  assert.strictEqual(socket.status, 101, 'desktop websocket: ' + socket.status);
  const refused = await get(path, { 'X-Botbook-Desktop': '127.0.0.1' });
  assert.strictEqual(refused.status, 401, 'a visitor cannot choose the address: ' + refused.status);
  const down = await get(path, { cookie: 'who=down' });
  assert.strictEqual(down.status, 503, 'unreachable desktop: ' + down.status);
  assert.strictEqual(JSON.parse(down.body).reason, 'desktop_unreachable');
  console.log('PASS: gateway desktop proxy, websocket, spoofed address and unreachable desktop');
  gateway.kill(); process.exit(0);
})().catch((error) => { console.error(error.message); gateway.kill(); process.exit(1); });
"""

with tempfile.TemporaryDirectory(prefix="botbook-proxy-") as directory:
    fixture = Path(directory)
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                    "-subj", "/CN=desktop", "-keyout", str(fixture / "key.pem"),
                    "-out", str(fixture / "cert.pem")], check=True, capture_output=True, timeout=30)
    (fixture / "stub.js").write_text(STUB)
    # The image runs as another user; this is a throwaway certificate.
    fixture.chmod(0o755)
    for file in fixture.iterdir():
        file.chmod(0o644)
    result = subprocess.run(
        ["docker", "run", "--rm", "--network", "none", "--entrypoint", "node",
         "--mount", f"type=bind,source={fixture},target=/fixture,readonly", IMAGE,
         "/fixture/stub.js"], capture_output=True, text=True, timeout=90)
    print(result.stdout + result.stderr, end="")
    raise SystemExit(result.returncode)
