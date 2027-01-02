"""Random programs with local fns and bound anonymous functions that take, return and keep capabilities.

Each program is written in two ways: with names, and expanded, where each use has a copy of the
function declared right there. Two things are checked:
  - what the compiler of main accepts with names, the trial accepts with names
  - the trial accepts a program with names exactly when main accepts it expanded

usage: python random_programs.py <emela of main> <emela of the trial> <first seed> <count> [directory for the programs that differ]"""
import concurrent.futures as cf, pathlib, random, re, subprocess, sys, tempfile
main, trial, first, count = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
keep = pathlib.Path(sys.argv[5]) if len(sys.argv) > 5 else None
HEAD = "import Std.State.{State}\n\n"
CAP, INT, LIST, THUNK, UNIT = "use State[Int]", "Int", "List[use State[Int]]", "fn() -> Int", "()"

class Gen:
    def __init__(s, seed): s.r = random.Random(seed); s.n = 0
    def name(s, p): s.n += 1; return f"{p}{s.n}"
    # An expression is a function of `expand` giving its text, so that both programs have the same choices.
    def call(s, f, args):
        def text(x):
            a = ", ".join(t(x) for t in args)
            if not x: return f"{f['name']}({a})"
            s.copy += 1
            c = f"{f['name']}c{s.copy}"
            return "{\n" + f["decl"](c, True) + f"\n{c}({a})\n}}"
        return text
    def expr(s, ty, env, d):
        r, opts = s.r, []
        vs = [n for n, t in env["vars"] if t == ty]
        if vs: opts += [lambda: (lambda n: lambda x: n)(r.choice(vs))] * 3
        if d > 0:
            fs = [f for f in env["fns"] if f["ret"] == ty]
            if fs:
                def go():
                    f = r.choice(fs); return s.call(f, [s.expr(t, env, d - 1) for t in f["params"]])
                opts += [go] * 4
        if ty == INT:
            opts += [lambda: lambda x: "1"]
            if d > 0:
                opts += [lambda: (lambda c: lambda x: f"{c(x)}.get()")(s.expr(CAP, env, 0))] * 2
                opts += [lambda: (lambda c: lambda x: f"{c(x)}.length()")(s.expr(LIST, env, 0))]
        if ty == LIST:
            opts += [lambda: (lambda c: lambda x: f"[{c(x)}]")(s.expr(CAP, env, 0))] * 2
        if ty == THUNK:
            opts += [lambda: (lambda c: lambda x: f"|| {c(x)}.get()")(s.expr(CAP, env, 0))] * 2
        if ty == UNIT:
            opts += [lambda: lambda x: "()"]
            ks = env["kept"]
            if ks:
                opts += [lambda: (lambda k, e: lambda x: f"{k}.set({e(x)})")(r.choice(ks), s.expr(LIST, env, 0))] * 2
        return r.choice(opts)()
    def fn(s, env):
        r = s.r; params = [r.choice([CAP, CAP, LIST, THUNK]) for _ in range(r.choice([1, 1, 2]))]
        ret = r.choice([INT, CAP, LIST, THUNK, UNIT, UNIT]); ps = [s.name("p") for _ in params]
        inner = dict(env, vars=env["vars"] + list(zip(ps, params)))
        body = s.expr(ret, inner, 2); local = r.random() < .5
        if r.random() < .3:
            g = s.fn(inner); inner = dict(inner, fns=inner["fns"] + [g]); rest = s.expr(ret, inner, 2)
            body = (lambda g, rest: lambda x: g["decl"](g["name"], x) + "\n" + rest(x))(g, rest)
        sig = ", ".join(f"{p}: {t}" for p, t in zip(ps, params))
        def decl(n, x):
            return f"fn {n}({sig}) {{\n{body(x)}\n}}" if local else f"{n} = |{sig}| {{\n{body(x)}\n}}"
        return dict(name=s.name("f"), params=params, ret=ret, decl=decl)
    def block(s, env, d):
        r, out = s.r, []
        for _ in range(r.randint(2, 4)):
            k = r.random()
            if k < .05 and env["fns"]:
                f = r.choice(env["fns"]); g = dict(f, name=s.name("f")); env = dict(env, fns=env["fns"] + [g])
                out.append((lambda f, g: lambda x: g["decl"](g["name"], x) if x else f"{g['name']} = {f['name']}")(f, g))
            elif k < .1:
                n, t = r.choice(env["vars"]); v = s.name("v"); env = dict(env, vars=env["vars"] + [(v, t)])
                out.append((lambda n, v: lambda x: f"{v} = {n}")(n, v))
            elif k < .4:
                f = s.fn(env); env = dict(env, fns=env["fns"] + [f])
                out.append((lambda f: lambda x: f["decl"](f["name"], x))(f))
            elif k < .6 and d > 0:
                a = s.name("s"); b = s.block(dict(env, vars=env["vars"] + [(a, CAP)]), d - 1)
                out.append((lambda a, b: lambda x: f"with {a} = State(1) {{\n{b(x)}\n}}")(a, b))
            elif k < .7 and d > 0 and env["vars"]:
                a = s.name("k"); init = s.expr(LIST, env, 0); b = s.block(dict(env, kept=env["kept"] + [a]), d - 1)
                out.append((lambda a, i, b: lambda x: f"with {a} = State({i(x)}) {{\n{b(x)}\n}}")(a, init, b))
            elif k < .8 and d > 0:
                a, v = s.name("s"), s.name("v"); t = r.choice([INT, LIST, THUNK, CAP])
                inner = dict(env, vars=env["vars"] + [(a, CAP)]); e = s.expr(t, inner, 2)
                out.append((lambda a, v, e: lambda x: f"{v} = with {a} = State(1) {{\n{e(x)}\n}}")(a, v, e))
                env = dict(env, vars=env["vars"] + [(v, t)])
            else:
                out.append((lambda e: lambda x: f"_ = {e(x)}")(s.expr(r.choice([INT, UNIT, LIST, THUNK, CAP]), env, 2)))
        out.append(lambda x: "()")
        return lambda x: "\n".join(t for t in (o(x) for o in out) if t)
    def programs(s):
        s.copy = 0
        b = s.block(dict(vars=[("s0", CAP)], fns=[], kept=["k0"]), 3)
        return [HEAD + "fn main() {\nwith s0 = State(0) {\nwith k0 = State([s0]) {\n" + b(x) + "\n}\n}\n}\n" for x in (False, True)]

tmp = pathlib.Path(tempfile.mkdtemp())
def check(exe, d):
    p = subprocess.run([exe, "check", str(d / "main.emel")], capture_output=True, timeout=120)
    t = (p.stdout + p.stderr).decode("utf-8", "replace")
    return p.returncode == 0, sorted(set(re.findall(r"^error\[(E\d+)|(panicked.*)", t, re.M)))
def one(seed):
    named, expanded = Gen(seed).programs(); ds = []
    for k, t in (("named", named), ("expanded", expanded)):
        d = tmp / f"{seed}_{k}"; d.mkdir(); (d / "main.emel").write_text(t, encoding="utf-8", newline="\n"); ds.append(d)
    return seed, check(main, ds[0]), check(trial, ds[0]), check(main, ds[1]), named, expanded
n = dict(main=0, trial=0, expanded=0); bad = 0; other = {}
with cf.ThreadPoolExecutor(10) as ex:
    for seed, m, t, e, named, expanded in ex.map(one, range(first, first + count)):
        n["main"] += m[0]; n["trial"] += t[0]; n["expanded"] += e[0]
        for c in e[1]: other[c[0] or c[1]] = other.get(c[0] or c[1], 0) + 1
        why = [w for w, x in (("compat", m[0] and not t[0]), ("accepts more than expanded", t[0] and not e[0]), ("accepts less than expanded", e[0] and not t[0])) if x]
        if why or any(c[1] for r in (m, t, e) for c in r[1]):
            bad += 1; print(seed, why, "main", m, "trial", t, "expanded", e)
            if keep:
                for k, x in (("named", named), ("expanded", expanded)):
                    d = keep / f"{seed}_{k}"; d.mkdir(parents=True, exist_ok=True); (d / "main.emel").write_text(x, encoding="utf-8", newline="\n")
print(f"{count} programs, accepted: {n}, differences: {bad}, errors of the expanded ones: {other}")
