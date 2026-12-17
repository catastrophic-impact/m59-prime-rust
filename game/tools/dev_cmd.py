import os, socket, sys
s = socket.create_connection(("127.0.0.1", int(os.environ.get("DEV_PORT", 7712))), timeout=120); s.sendall((" ".join(sys.argv[1:]) + "\n").encode()); b = b""
while not b.endswith(b"\n.\n"):
    d = s.recv(65536)
    if not d: break
    b += d
print(b[:-3].decode().rstrip())
