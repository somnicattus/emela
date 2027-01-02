"""Random fns without a return type that build values with set type arguments. For each program, the fns that A rejects are
removed until it accepts the rest, and the rest is checked with B. A program that B rejects is printed.
Both run with the same environment, so EMELA_OPEN has an effect only on a build of this branch.
usage: random_programs.py <emela A> <emela B> <number of programs> [first seed]"""
import concurrent.futures as cf, os, random, re, subprocess, sys, tempfile
A, B, COUNT = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), int(sys.argv[3]); SEED = int(sys.argv[4]) if len(sys.argv) > 4 else 1
HEAD = '''error Bad
error Late

effect Tick {
  fn tick() -> ()
}

effect Tock {
  fn tock() -> ()
}

effect Slow {
  suspend fn slow() -> ()
}

type Box[E, R](run: fn() -> () fails E uses { R })

fn wrap[E, R](f: fn() -> () fails E uses { R }) -> Box[E, R] { Box(run: f) }
fn tick() -> () uses { Tick } { t <- Tick
  t.tick() }
fn tock() -> () uses { Tock } { t <- Tock
  t.tock() }
fn slow() -> () uses { Slow } { t <- Slow
  t.slow() }
fn same[E, R](a: Box[E, R], b: Box[E, R]) -> Box[E, R] { a }
fn join[E, F, M, R](a: Box[E, M], b: Box[F, R]) -> Box[E | F, { M, R }] { wrap(|| { (a.run)()
  (b.run)() }) }
fn split[E, M, R](a: Box[E, { M, R }], m: Box[E, M]) -> Box[E, R] { wrap(|| ()) }
fn split_calm[E, M, R: Immediate](a: Box[E, { M, R }], m: Box[E, M]) -> Box[E, M] { m }
fn with_tock[E, R](a: Box[E, { Tock, R }]) -> Box[E, { Tock, R }] { a }
fn less_tick[E, R](a: Box[E, { Tick, R }]) -> Box[E, R] { wrap(|| ()) }
fn less_bad[E, R](a: Box[Bad | E, R]) -> Box[E, R] { wrap(|| ()) }
fn calm[E, R: Immediate](a: Box[E, R]) -> Box[E, R] { a }
fn pure_[E, R: Pure](a: Box[E, R]) -> Box[E, R] { a }
fn only_tick[E](a: Box[E, Tick]) -> Box[E, Tick] { a }
fn only_none(a: Box[{}, {}]) -> Box[{}, {}] { a }
fn ticks_bad(a: Box[Bad, { Tick, Tock }]) -> Box[Bad, { Tick, Tock }] { a }
'''
def gen(rng, n):
    fns = []
    def expr(i, names, d):
        r = rng.random()
        if d <= 0 or r < .25:
            pool = names + [f"g{j}()" for j in range(i)]
            if pool and rng.random() < .75: return rng.choice(pool)
            return "wrap(|| %s)" % rng.choice(["()", "tick()", "tock()", "slow()", "fail Bad", "fail Late"])
        s = lambda: expr(i, names, d - 1)
        k = rng.randrange(15)
        if k < 2: return f"same({s()}, {s()})"
        if k < 5: return f"join({s()}, {s()})"
        if k == 5: return f"split({s()}, {s()})"
        if k == 6: return f"split_calm({s()}, {s()})"
        if k == 7: return f"with_tock({s()})"
        if k == 8: return f"less_tick({s()})"
        if k == 9: return f"less_bad({s()})"
        if k == 10: return f"{rng.choice(['calm','calm','pure_'])}({s()})"
        if k == 11: return f"{rng.choice(['only_tick','only_none','ticks_bad'])}({s()})"
        if k == 12: return "wrap(|| { (%s.run)() })" % (rng.choice(names) if names else "wrap(|| tick())")
        if k == 13 and names: return "wrap(|| { (%s.run)() escape { Bad -> () } })" % rng.choice(names)
        return f"(if 1 == 1 {{ {s()} }} else {{ {s()} }})"
    for i in range(n):
        names, body = [], []
        for v in range(rng.randrange(3)):
            body.append(f"v{v} = {expr(i, names, 2)}"); names.append(f"v{v}")
            if rng.random() < .25: body.append(f"(v{v}.run)()" + rng.choice(["", " escape { Bad -> () }"]))
        e = expr(i, names, 2)
        q = rng.random()
        if q < .12: e = f"[{e}, {expr(i, names, 1)}]"
        elif q < .2: e = f"Some({e})"
        elif q < .28: e = f"|| {{ _ = {e}\n  () }}"
        fns.append((i, body + [e], q >= .28))
    return fns
def src(fns, sigs={}):
    out = [HEAD]
    for i, body, _ in fns:
        h, t = sigs.get(i, ("", ""))
        out.append(f"fn g{i}{h}(){t} {{\n  " + "\n  ".join(body) + "\n}\n")
    return "\n".join(out)
def check(exe, d, text, *cmd):
    os.makedirs(d, exist_ok=True); p = os.path.join(d, "main.emel")
    open(p, "w", encoding="utf-8", newline="\n").write(text)
    r = subprocess.run([exe, *(cmd or ("check",)), p], capture_output=True, cwd=d)
    return r.returncode, (r.stdout + r.stderr).decode("utf-8", "replace")
def prune(fns, out, text):
    lines = text.split("\n"); bad = set()
    for m in re.finditer(r"main\.emel:(\d+):", out):
        for l in range(int(m[1]) - 1, -1, -1):
            g = re.match(r"fn g(\d+)", lines[l])
            if g: bad.add(int(g[1])); break
    more = True
    while more:
        more = False
        for i, body, _ in fns:
            if i not in bad and any(int(x) in bad for x in re.findall(r"\bg(\d+)\(\)", "\n".join(body))): bad.add(i); more = True
    return [f for f in fns if f[0] not in bad], bad
def one(seed, tmp):
    rng = random.Random(seed); fns = gen(rng, 30); d = os.path.join(tmp, str(seed))
    # Lists and functions are not of type Box: nothing may use them.
    notbox = {i for i, _, ok in fns if not ok}
    fns = [(i, [re.sub(r"\bg(\d+)\(\)", lambda m: "wrap(|| tick())" if int(m[1]) in notbox else m[0], l) for l in b], o) for i, b, o in fns]
    while True:
        t = src(fns); c, out = check(A, d, t)
        if c == 0: break
        fns2, bad = prune(fns, out, t)
        if not bad: return seed, "prune failed", out[:600], 0, 0
        fns = fns2
    c, out = check(B, d + "b", t)
    if c: return seed, "B rejects", out[:1500], len(fns), 0
    return seed, "", "", len(fns), 0
if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, cf.ThreadPoolExecutor(6) as ex:
        n = o = 0; kinds = {}
        for seed, kind, out, k, op in ex.map(lambda s: one(s, tmp), range(SEED, SEED + COUNT)):
            n += k; o += op; kinds.setdefault(kind or "ok", []).append(seed)
            if kind and len(kinds[kind]) <= 2: print("==", seed, kind, "\n", out)
        print("ok:", len(kinds.pop("ok", [])), "programs,", n, "fns accepted by A;", kinds)
