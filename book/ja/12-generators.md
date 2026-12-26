# 12. ジェネレータと `for`

第 4 章では、コレクション関数、再帰、`loop` 式を使って純粋な繰り返しを書く方法を見ました。しかし場面によっては、ファイルから行を 1 行ずつ読む、API からページを順に取得する、無限列をたどるといったように、値を 1 つずつ遅延生成し、途中で止めたら残りを計算せず生産側のリソースも確実に片付けたいことがあります。

Emela はプル型の値生成のための*ジェネレータ*（`Std.Generator`）、その上に構築されたシーケンス（`Std.Seq`）、そしてそれを走査する `for` 式を備えています（`[fn.loop]`、`[api.std.generator]`、`[api.std.seq]`）。ジェネレータは `with` で開く組み込みハンドラであるため、途中で閉じても内部のすべての `release` が実行されます（第 11 章）。また、第 13 章で複数の並行タスクへ進む前に、単一ファイバ上での Emela の中断モデルをここで導入します。

## `for` と `Std.Seq`

`for` 式は、シーケンスが生成（yield）する値ごとに本体を実行し、ステップごとに新しい変数を束縛します（`[fn.loop]`）。

```emel
import Std.Console.{Console, SystemConsole}
import Std.Seq

fn show_first_long(lines: List[String]) -> () uses { Console } {
  console <- Console
  for line <- Seq.from_list(lines) {
    if String.length(line) > 5 {
      console.print_line(line)
      break
    }
  }
}

fn main() {
  with SystemConsole {
    show_first_long(["hi", "emela", "generator", "ignored"])
  }
}
```

```console
$ emela run
generator
```

- `for pattern <- source { body }` は型 `()` の式です。変数は変化せず `for` の値も `()` であるため、`for` は純粋な値を積み上げるのではなく、本体がエフェクト（出力、`State` の更新、別のジェネレータへの yield、あるいは失敗）を行うときに使います。
- `<-` の左辺は束縛と同じく反駁不能なパターンです（`for (total, item) <- ...`、E3108）。
- `break` は型 `Never` の式で、字句的に最も内側の `for` を終了します。値は取らず、エラーでもないため `escape` には捕捉されません。`for` の外側や、本体内の無名関数・ローカル `fn`・別の `for` の右辺に `break` を書くとコンパイルエラー（E3113）になります。

`Std.Seq` はシーケンスに対する合成可能な操作を提供します（`[api.std.seq]`）。シーケンスとは `fn(use Yield[A, ()]) -> () fails E uses { R }` 型の関数（仕様では `Seq[A, E, R]` と表記）です。変換関数は、消費側が要素を引き出すまで元を実行せずに新しいシーケンスを返します。

```emel
import Std.Seq

fn main() {
  xs = Seq.from_list([1, 2, 3, 4, 5, 6, 7, 8])
    |> Seq.filter(|n| n % 2 == 0)
    |> Seq.map(|n| n * 10)
    |> Seq.take(3)
    |> Seq.to_list
  dbg(xs)

  running = Seq.from_list([10, 20, 30])
    |> Seq.scan(0, |acc, x| acc + x)
    |> Seq.to_list
  dbg(running)
  ()
}
```

```console
$ emela run
[20, 40, 60]
[(10, 10), (30, 20), (60, 30)]
```

| 関数 | 働き |
|---|---|
| `Seq.from_list(xs)` | `xs` の要素を先頭から順に生成する |
| `Seq.map(seq, f)` | 各要素に対して `f(x)` を生成する |
| `Seq.filter(seq, keep)` | `keep(x)` が `True` になる要素だけを生成する |
| `Seq.take(seq, n)` | 先頭 `n` 個の要素を生成して `seq` を閉じる（`n <= 0` のときは `seq` を開始しない） |
| `Seq.scan(seq, init, f)` | 各要素で `acc` を `f(acc, x)` に更新し `(acc, x)` を生成する |
| `Seq.to_list(seq)` | 生成されたすべての要素を `List` に集める |
| `Seq.find(seq, matches)` | 最初に条件を満たした要素を `Option` で返し `seq` を閉じる |
| `Seq.fold(seq, init, f)` | 先頭から要素を畳み込む |

`Seq` の関数に渡すコールバック `f`、`keep`、`matches` は純粋（`fails {} uses {}`）です。変換にエフェクトやエラーが必要な場合は、`for` で要素を受け取りながら変換結果を `yield` するジェネレータを書きます。

## ジェネレータを書く（`Yield` と `Generator`）

シーケンスの土台にあるのは、`Std.Generator` の 2 つの組み込み `@intrinsic` エフェクト `Yield[Y, I]` と `Generator[Y, I, A, E]` です（`[api.std.generator]`）。

```emel
@intrinsic
pub effect Yield[Y, I] {
  suspend fn yield(value: Y) -> I
}

pub enum Step[Y, A] {
  Yielded(Y)
  Done(A)
}
  derive Eq, Show

@intrinsic
pub effect Generator[Y, I, A, E] {
  suspend fn next(input: I) -> Step[Y, A] fails E
}

@intrinsic
pub handler Generator[Y, I, A, E, R](
  body: fn(use Yield[Y, I], I) -> A fails E uses { R },
): Generator[Y, I, A, E]
```

生産側は `use Yield[Y, I]` ケイパビリティを受け取り、値の準備ができたら `out.yield(value)` を呼び出します。消費側は `with` で `Generator` を開き、`g.next(input)` で駆動します。

```emel
import Std.Generator.{Generator, Yield}

fn count_from(out: use Yield[Int, ()], start: Int) -> () {
  loop step(n: start) {
    out.yield(n)
    step(n + 1)
  }
}

fn main() {
  with g = Generator(|out, _: ()| count_from(out, 1)) {
    dbg(g.next(()))
    dbg(g.next(()))
    dbg(g.next(()))
    ()
  }
}
```

```console
$ emela run
Yielded(1)
Yielded(2)
Yielded(3)
```

- `count_from` は無限に値を生成しますが、`main` は 3 つだけ引き出してきれいに終了します。
- `Yield` は名前では提供されません。`Generator` ハンドラが本体へ第 1 引数として `use Yield[Y, I]` ケイパビリティを渡します。ケイパビリティは個別に追跡されるため、ジェネレータを入れ子にしてもどのジェネレータが `yield` を受け取るかが混ざることはなく、それぞれの `out.yield(v)` は `out` を作ったジェネレータへ届きます。
- 本体は `out` を補助関数やハンドラ、さらには（第 13 章の）ジェネレータ内で開始したタスクへ渡すこともできますが、型システムは `out` がジェネレータ本体の外へ漏れることを引き続き禁止します（E4405）。
- 第 2 型パラメータ `I` は双方向のやり取りを支えます。最初の `g.next(input)` に渡した `input` は `body` の第 2 引数になり、2 回目以降の `g.next(input)` に渡した値は、ジェネレータが停止していた `out.yield(...)` 呼び出しの戻り値になります。

```emel
import Std.Generator.{Generator, Yield}

fn accumulator(out: use Yield[Int, Int], first: Int) -> Int {
  loop step(total: first) {
    delta = out.yield(total)
    if delta == 0 { total } else { step(total + delta) }
  }
}

fn main() {
  with g = Generator(accumulator) {
    dbg(g.next(10))
    dbg(g.next(5))
    dbg(g.next(3))
    dbg(g.next(0))
    dbg(g.next(99))
    ()
  }
}
```

```console
$ emela run
Yielded(10)
Yielded(15)
Yielded(18)
Done(18)
Done(18)
```

- `body` がいったん終了すると、その後の `g.next(...)` 呼び出しは `body` を再実行せず、毎回同じ `Done(a)` を返します（エラーや欠陥で終わっていた場合は毎回同じエラーや欠陥になります）。
- `next` を停止させるのは `Yield` だけです。`body` が使う他のエフェクト `R` は `Generator` の要件になり、通常どおり `with` の外側から提供されます。重要な点として、`Generator` 自体は **`Async` を要求しません**。`count_from` や `accumulator` のような純粋なジェネレータは同期的に動き、`with` の外側では `R` が空（したがって `Immediate`）になります（`[effect.async]`、第 13 章）。

## `for` の仕組み

`for` 式は独立したランタイム機構ではなく、`Generator` と `loop` の省略形です（`[fn.loop]`）。

```emel
# これは：
for x <- e {
  body
}

# 次と同じ意味になります（`break` はループを抜ける）：
with g = Generator(|out, _| e(out)) {
  loop step() {
    g.next(()) match {
      Yielded(x) -> {
        body
        step()
      }
      Done(_) -> ()
    }
  }
}
```

この展開から、実務上のいくつかの規則が直接導かれます。

- **ソース `e` の書き方。** `e` は `use Yield[Y, ()]` を受け取る関数でなければなりません（戻り値 `A` は捨てられるため、`fail` や `panic` で終わるソースにダミーの戻り値は不要です）。`out` だけを取るトップレベル関数は名前でそのまま書け（`for x <- ticks { ... }`）、追加の引数を持つ関数は無名関数で包みます（`for n <- |out| count_from(out, 10) { ... }`）。その場で生成するなら無名関数の本体として書きます（`for n <- |out| { ... } { ... }`）。
- **エラーとエフェクトの自然な伝播。** `e`（の評価および本体）と `body` の `E` と `R` は、そのまま `for` 式の `E` と `R` になります。
- **あらかじめ束縛したクロージャを `e` に渡せない。** `for` ごとに新しい `Yield` ケイパビリティが作られます。ローカル `fn` や変数に束縛された無名関数はケイパビリティパラメータについて多相化されないため（`[fn.block]`）、`for` の外で `src = |out| count_from(out, 1)` と定義してから `for x <- src { ... }` と書くと、その `for` のケイパビリティがスコープ外へ漏れることになりコンパイルエラー（E4405）になります。`<-` の右辺に無名関数を直接書くか、`Seq.from_list(xs)` のようなトップレベル関数を使ってください。
- **非 `Immediate` な `fn` 操作の中の `for`。** `g.next(())` は `suspend fn` 操作であるため、`R` が `Immediate` でない通常の `fn` 操作の実装内に `for` を直接書くと、たとえ `List` を走査するだけでもエラー（E4303）になります。その `for` を自身の `R` が `Immediate` な補助関数へ移せば検査を通ります（`[fn.loop]`、`[effect.decl]`）。

## クローズ、`release`、枯渇

ジェネレータは `with` の中で生きるため、通常終了・`break`・`Seq.take`・エラー・欠陥のいずれで `with` を抜けても、`Generator` の `release` が走ってジェネレータを*閉じます*（`[api.std.generator]`）。

```emel
import Std.Console.{Console, SystemConsole}
import Std.Generator.{Yield}
import Std.Seq

effect Source {
  fn next_line(index: Int) -> Option[String]
}

handler OpenSource: Source {
  init {
    console <- Console
    console.print_line("source opened")
    Self
  }

  release {
    console <- Console
    console.print_line("source closed")
  }

  fn next_line(index) {
    if index < 5 { Some("line #{index}") } else { None }
  }
}

fn stream_lines(out: use Yield[String, ()]) -> () uses { Console } {
  with OpenSource() {
    src <- Source
    loop step(i: 0) {
      src.next_line(i) match {
        Some(line) -> {
          out.yield(line)
          step(i + 1)
        }
        None -> ()
      }
    }
  }
}

fn main() {
  with SystemConsole {
    first_two = stream_lines |> Seq.take(2) |> Seq.to_list
    console <- Console
    console.print_line("got: #{first_two}")
  }
}
```

```console
$ emela run
source opened
source closed
got: ["line 0", "line 1"]
```

- `Seq.take(2)` が `"line 1"` の後で読み取りを止めると、`Generator` の `release` が停止中の `out.yield("line 1")` で `stream_lines` に割り込み、`with OpenSource()` ブロックをアンワインドします。その結果、`to_list` が返る前に `"source closed"` が出力されます。
- 一度も `next` を呼ばれずに閉じられたジェネレータ（`Seq.take(stream_lines, 0)` など）では `body` が開始されないため、`OpenSource` の `init` も実行されません。
- ハンドラの `release` が `Yield` ケイパビリティを直接使うことは禁止されています（E4016、`[effect.handler]`）。ジェネレータが閉じられている間は、もう二度と `next` が呼ばれることはないからです。それでも `release` が、ジェネレータの `Yield` ケイパビリティを保持する別エフェクトのハンドラ経由で間接的に `yield` へ到達すると、その `yield` は `with` の内側から誰も起こせないまま永久に待つことになります。Emela はこれを直ちに*局所枯渇*（`deadlock`、`[dyn.suspend]`）として検出します。枯渇の仕組み全体は第 13 章で詳しく扱います。

## まとめ

- `for pattern <- source { body }` はジェネレータが生成する値を遅延走査する型 `()` の式であり、`break`（型 `Never`）は最も内側の `for` を抜けます。
- `Std.Seq` は `fn(use Yield[A, ()]) -> () fails E uses { R }` に対する合成可能な遅延シーケンス操作（`from_list`、`map`、`filter`、`take`、`scan`、`to_list`、`find`、`fold`）を提供します。
- `Generator` と `Yield` は組み込みの `@intrinsic` エフェクト／ハンドラであり、`Async` を要せずに一方向の列生成も双方向の `next(input)`／`yield(value)` 通信も支えます。
- `for` は `with g = Generator(...)` と `g.next(())` を呼ぶ `loop` へ直接展開されます。
- ジェネレータを閉じる（`break`、`Seq.take`、`with` の終了）と、停止中の本体へ割り込みがかかり、内部のすべての `release` が確定的に実行されます。`release` 自身が `Yield` ケイパビリティを使うことはできません（E4016）。

第 13 章では、この同じ中断・割り込み・枯渇のモデルを単一のジェネレータから複数の並行タスクへと広げます。
