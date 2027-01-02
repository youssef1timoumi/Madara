"""Two small go-betweens for the scripts here. Both listen on this computer only.

helper.py sign-in   passes xtool 1.26's questions to the server it uses anyway (ani.sidestore.io), and
                    asks again while that says it's busy. It keeps nothing, and logs no contents.
helper.py usb       in WSL: passes what's for the iPhone to Apple's driver on Windows.

They say which port they have on the first line.
"""
import http.client
import http.server
import shutil
import socket
import ssl
import subprocess
import sys
import threading
import time

SERVER = "ani.sidestore.io"
BUSY = (429, 502, 503, 504)


def pour(read, write, end):
    try:
        while data := read():
            write(data)
    except (OSError, ValueError):
        pass
    finally:
        end()


def quiet(close):
    def done():
        try:
            close()
        except OSError:
            pass
    return done


class SignIn(http.server.BaseHTTPRequestHandler):
    kept = {}

    def do_GET(self):
        if self.headers.get("Upgrade", "").lower() == "websocket":
            return self.tunnel()
        size = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(size) if size else None
        what = (self.command, self.path, body)
        code, data, kind = self.kept.get(what, (0, b"", ""))[:3]
        if what not in self.kept or time.time() - self.kept[what][3] > 25:
            code, data, kind = self.ask(body)
            if code == 200:
                # Good for half a minute, and so many questions less for a busy server.
                self.kept[what] = (code, data, kind, time.time())
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    do_POST = do_GET

    def ask(self, body):
        heads = {k: v for k, v in self.headers.items() if k.lower() in ("content-type", "accept", "user-agent")}
        until = time.time() + 55
        while True:
            answer = (502, b"{}", "application/json")
            try:
                up = http.client.HTTPSConnection(SERVER, timeout=15)
                up.request(self.command, self.path, body, heads)
                got = up.getresponse()
                answer = (got.status, got.read(), got.headers.get("Content-Type", "application/json"))
                up.close()
            except (OSError, http.client.HTTPException) as e:
                print(self.path, e, file=sys.stderr)
            if answer[0] not in BUSY or time.time() > until:
                return answer
            time.sleep(2.5)

    def tunnel(self):
        """The first sign-in on a computer talks back and forth."""
        self.close_connection = True
        ask = [f"GET {self.path} HTTP/1.1", f"Host: {SERVER}"]
        ask += [f"{k}: {v}" for k, v in self.headers.items() if k.lower() not in ("host", "origin")]
        up = ssl.create_default_context().wrap_socket(socket.create_connection((SERVER, 443), 15), server_hostname=SERVER)
        up.settimeout(120)
        up.sendall(("\r\n".join(ask) + "\r\n\r\n").encode())
        mine = self.connection
        end = quiet(lambda: mine.shutdown(socket.SHUT_RDWR))
        threading.Thread(target=pour, args=(lambda: up.recv(65536), mine.sendall, end), daemon=True).start()
        pour(lambda: self.rfile.read1(65536), up.sendall, quiet(up.close))

    def log_message(self, *_):
        pass


WINDOWS = (
    "$c = New-Object Net.Sockets.TcpClient('127.0.0.1', 27015); $c.NoDelay = $true; $s = $c.GetStream();"
    "$in = [Console]::OpenStandardInput().CopyToAsync($s); $out = $s.CopyToAsync([Console]::OpenStandardOutput());"
    "[void][Threading.Tasks.Task]::WaitAny($in, $out); $c.Close(); [Environment]::Exit(0)"
)


def driver():
    """A way to Apple's driver: straight, where WSL shares Windows' network, or through a process there."""
    try:
        up = socket.create_connection(("127.0.0.1", 27015), 1)
        up.settimeout(None)
        return lambda: up.recv(65536), up.sendall, quiet(lambda: up.shutdown(socket.SHUT_RDWR))
    except OSError:
        pass
    shell = shutil.which("powershell.exe") or "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe"
    up = subprocess.Popen([shell, "-NoProfile", "-NonInteractive", "-Command", WINDOWS], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, bufsize=0)
    return lambda: up.stdout.read(65536), up.stdin.write, quiet(up.kill)


def pass_on(phone):
    try:
        read, write, close = driver()
    except OSError as e:
        print(e, file=sys.stderr)
        phone.close()
        return
    end = quiet(lambda: phone.shutdown(socket.SHUT_RDWR))
    threading.Thread(target=pour, args=(read, phone.sendall, end), daemon=True).start()
    pour(lambda: phone.recv(65536), write, close)


def main():
    if sys.argv[1:] == ["sign-in"]:
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), SignIn)
        print(server.server_port, flush=True)
        server.serve_forever()
    elif sys.argv[1:] == ["usb"]:
        with socket.create_server(("127.0.0.1", 0)) as server:
            print(server.getsockname()[1], flush=True)
            while True:
                threading.Thread(target=pass_on, args=(server.accept()[0],), daemon=True).start()
    else:
        sys.exit(__doc__)


main()
