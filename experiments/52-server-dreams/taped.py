import http.client, json, os, subprocess, sys, tempfile, time

ONE = """let db = Sqlite.connect("DB")
db.execute("create table if not exists t (n integer)", [])
fn handle(request: Request) -> Response {
    let rows = db.query("select $1 as n", [request.path])
    return Response.text("right ${rows[0].n}")
}
Http.serve(18553, handle)
"""
CHANGES = {
    "as it was": lambda source: source,
    "another answer": lambda source: source.replace("right ${rows[0].n}", "wrong"),
    "another query": lambda source: source.replace("select $1 as n", "delete from t where n = $1"),
    "one query more": lambda source: source.replace("    let rows", "    db.query(\"select 2\", [])\n    let rows"),
    "one query less": lambda source: source.replace("db.query(\"select $1 as n\", [request.path])", "[{ n: \"/a\" }]"),
}
binary = os.path.abspath(sys.argv[1])
with tempfile.TemporaryDirectory() as folder:
    program, tape = os.path.join(folder, "server.kp"), os.path.join(folder, "day.tape")
    open(program, "w").write(ONE.replace("DB", os.path.join(folder, "t.sqlite")))
    server = subprocess.Popen([binary, "--record", tape, program], stdout=subprocess.DEVNULL)
    try:
        for path in ("/a", "/b"):
            for _ in range(100):
                try:
                    link = http.client.HTTPConnection("127.0.0.1", 18553)
                    link.request("GET", path)
                    print(path, link.getresponse().read().decode())
                    break
                except ConnectionRefusedError:
                    time.sleep(0.05)
    finally:
        server.terminate()
        server.wait()
    head, *rest = open(tape).read().splitlines()
    print("the answer is in the recording:", "right /a" in "\n".join(rest))
    print("the query is in the recording:", "select $1" in "\n".join(rest))
    for name, change in CHANGES.items():
        first = json.loads(head)
        first["source"] = change(first["source"])
        text = json.dumps(first, separators=(",", ":"))
        changed = os.path.join(folder, "changed.tape")
        open(changed, "w").write("\n".join([text, *rest]) + "\n")
        try:
            done = subprocess.run([binary, "replay", changed], capture_output=True, text=True, timeout=5)
        except subprocess.TimeoutExpired:
            print(f"{name:16} never ends")
            continue
        print(f"{name:16} exit {done.returncode}, on standard error: {done.stderr.strip()[:200] or 'nothing'}")
