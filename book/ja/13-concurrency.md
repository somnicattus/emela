# 13. 中断と構造化並行性

第 6 章では、`clock.sleep(100)` が待機を伴うにもかかわらず通常の関数呼び出しと同じように書けることを見ました。また第 12 章ではジェネレータによるプル型の中断を導入しました。この章では中断の仕組み全般を解説し、関数や呼び出しに印を付けずに型システムが中断可能性をどう追跡するか、そしてハンドラの上にタスク・コンビネータ・枯渇検出・同期機構がどのように構築されているかを見ていきます（`[effect.decl]`、`[effect.async]`、`[type.effect-bound]`、`[task]`、`[dyn.suspend]`）。

## `suspend fn`、`Async`、`Immediate`

中断し得ることを示すのは本体のない宣言だけです。すなわち `effect` 内の `suspend fn` 操作や `suspend handler` メンバ（`[effect.decl]`）、および `@external suspend fn`（`[ext.decl]`）です。ハンドラは `suspend fn` 操作も通常の `fn` として値を直接返して実装します。`resume` パラメータも露出した継続もありません（`[effect.handler]`）。

```emel
import Std.Clock.{Clock}

effect Delay {
  suspend fn pause(ms: Int) -> ()
}

handler InstantDelay: Delay {
  fn pause(_) {
    ()
  }
}

handler RealDelay: Delay {
  fn pause(ms) {
    clock <- Clock
    clock.sleep(ms)
  }
}

fn step(n: Int) -> Int uses { Delay } {
  delay <- Delay
  delay.pause(50)
  n + 1
}

fn run_immediate[R: Immediate](f: fn() -> Int uses { R }) -> Int uses { R } {
  f()
}

fn main() {
  result = run_immediate(|| with InstantDelay { step(41) })
  dbg(result)
  ()
}
```

```console
$ emela run
42
```

- `step` は通常の呼び出し構文で `delay.pause(50)` を呼び出しており、シグネチャにも `uses { Delay }` としか書いていません。関数が中断し得るかどうかは、その `R` に含まれるエフェクトから決まります。
- `handler InstantDelay` では、`fn pause(_)` がその場で `()` を返します。ハンドラの実装に `suspend fn` と書くとコンパイルエラー（E4017）になります。本体が中断してよいかどうかは `effect` 宣言の側ですでに決まっているからです。
- 実際に中断するかどうかはハンドラによって決まります。`InstantDelay` は中断するものを何も呼ばないため、`with InstantDelay { step(41) }` で `Delay` を提供すると `R` から `Delay` が取り除かれて非 `Immediate` な要素が残らず、式全体が `Immediate` となって `run_immediate` に渡せます。これに対して `RealDelay` は `clock.sleep(ms)` を呼ぶため要件に `Clock` が残り、`with RealDelay { step(41) }` は `run_immediate` に渡せません。
- `Async` は、ホストからの完了を待つことを表すホストエフェクトです（`[effect.async]`、`[effect.host]`）。ユーザーが `Async` のハンドラを書いたり、`<-` や `use` で取得したりすることはできず、ホスト（`main`、テスト、エクスポート）だけが提供します。`Async` を要求するのは `@external suspend fn` だけです（また `Async` を含む集合には `Io` も含まれます、`[effect.host-access]`）。Emela 内で作業を調整する組み込みの中断ハンドラ――`Tasks`、`Task.Background`、`Semaphore`、`Queue`、`Generator`――は **`Async` を要求しません**。
- 通常の `fn` 操作は中断できません（`[effect.decl]`）。本体は `Immediate` な `R` を持つか、中断し得る呼び出しを一切含まないかのいずれかでなければなりません（E4303）。

### `Immediate` を強制する

ホスト関数に渡すコールバック（第 17 章）など、中断しては困る場所があります。Emela は言語中のあらゆる関数や呼び出しに印を付ける代わりに、組み込みのエフェクト集合制約 `R: Immediate` で「中断してはならない」ことを表現します（`[type.effect-bound]`）。

- `suspend fn` も `suspend handler` メンバも持たず、`Async` でもないエフェクトは `Immediate` です。`Io`、`External`、およびホスト種別（`ProcessHost`、`PageHost`、`[effect.host-kind]`）はいずれも `Immediate` です。
- すべての要素が `Immediate` であるエフェクト集合は `Immediate` です（空集合は `Immediate` です）。

`Clock`（`sleep` が `suspend fn`）を使う関数を `run_immediate` に渡すとコンパイルエラーになります。

```emel
import Std.Clock.{Clock, SystemClock}

fn wait_and_add(n: Int) -> Int uses { Clock } {
  clock <- Clock
  clock.sleep(10)
  n + 1
}

fn run_immediate[R: Immediate](f: fn() -> Int uses { R }) -> Int uses { R } {
  f()
}

fn main() {
  with SystemClock {
    dbg(run_immediate(|| wait_and_add(41)))
    ()
  }
}
```

```console
$ emela check
error[E4302]: effect `Clock` may suspend, but `R` of `run_immediate` must be `Immediate`
    ╭─[ src/main.emel:15:9 ]
    │
 15 │     dbg(run_immediate(|| wait_and_add(41)))
    │         ──────┬──────
    │               ╰────────
────╯

1 error
```

## タスクとファイバ

並行処理は*ファイバ*上の*タスク*として実行されます。ファイバは単一スレッド上で協調的にスケジューリングされる軽量な実行単位です（`[task.basic]`）。現在の仕様には OS スレッドもロックも並列実行（パラレリズム）もありません（`[task.parallel]`）。タスクがプログラムを高速化するのは純粋な CPU 計算を分割するときではなく、ネットワークリクエスト・タイマー・I/O などの待ち時間を重ね合わせられるときです。

ファイバは協調的に切り替わるため、スケジューリングは単純かつ決定的です（`[task.basic]`）。

- タスクは、まだ結果が揃っていない何か（結果が出ていない `suspend fn` 操作、またはホストの完了）を待つか、終了するまで走り続けます。待たない呼び出しではタスクが切り替わらず、ランタイムが公平性のために自動 yield を差し込むことも**ありません**。
- 実行可能になったタスクは FIFO 順――実行可能になった順――に実行されます。
  - 開始されたタスクは、それを開始したタスクが次に待つか終わったときに実行可能になります（その前に複数開始されていた場合は開始順に並びます）。
  - 待っていたタスクは、その待ちに答えが返ったときに実行可能になります（`Queue` の `close` や複数の待ち手が `join` していたタスクの終了のように一度に複数が起こされるときは、待ち始めた順に起こされます）。
  - 待っていたタスクが割り込まれたときは、その時点で実行可能になります。
- タスクを切り替えるとき、ランタイムはホストが届けた完了を受け取ることがあります（有限回の切り替えの後には必ず受け取るため、互いに起こし合うタスクがホストを締め出し続けることはありません。ただし `R` が `Immediate` な `with` の内側は先に最後まで走り切ります）。
- *中断点*（suspension point）とは、`suspend fn` 操作の呼び出し、`@external suspend fn` の呼び出し、または `suspend handler` メンバを開く箇所です。割り込みはここで効力を発揮します。

中断し得る呼び出しを含まない区間は、他のタスクから見て*アトミック*に実行されます。

- `st.set(st.get() + 1)` の途中に他のタスクが割り込むことはありません。
- `Immediate` な関数は他のタスクから見てアトミックに実行されます。その内部で開始したタスクはその内部どうしだけで切り替わります。
- `x = st.get(); helper(); st.set(x + 1)` では、`helper` の `R` が `Immediate` でない限り `helper()` の間に他のタスクが走り得ます。

## `Tasks`

すべてのタスクは、そのライフタイムを区切る `with` 内のハンドラに属します（`[task.group]`）。

```emel
import Std.Clock.{Clock, TestClock}
import Std.Console.{Console, SystemConsole}
import Std.Instant
import Std.State.{State}
import Std.Task.{Tasks}

fn fetch(name: String, ms: Int) -> String uses { Clock, Console } {
  clock <- Clock
  console <- Console
  clock.sleep(ms)
  console.print_line("done #{name}")
  name
}

fn main() {
  start = Instant.from_unix_milliseconds(0)
  with SystemConsole {
    (pair, end) = State.run(start, || {
      with TestClock {
        with tasks = Tasks() {
          a = tasks.start(|| fetch("user", 100))
          b = tasks.start(|| fetch("orders", 40))
          (a.join(), b.join())
        }
      }
    })
    console <- Console
    console.print_line("pair: #{pair}, elapsed: #{Instant.to_unix_milliseconds(end)}ms")
  }
}
```

```console
$ emela run
done orders
done user
pair: ("user", "orders"), elapsed: 100ms
```

2 つの `fetch` は重なって実行され、`orders` は 40ms、`user` は 100ms で終わり、仮想時刻の合計は 140ms ではなく 100ms になります。`Tasks()` も `TestClock` も `Async` を要求しません。

- `tasks.start(f)` は `f` をキューに積んで中断せず直ちに `Task[A]` を返します。新しいタスクは現在のタスクが次に待つか終わったときに走り始めます。`a.join()` は `Std.Task.join` を呼び出し、`a` の型に記録された `Tasks` ケイパビリティ上の `suspend fn join` 操作を実行して完了を待ちその値を返します（ケイパビリティに対して `tasks.join(a)` と直接呼ぶとコンパイルエラー E4409 になります。2 回目以降の `join` は記憶された値を即座に返します）。
- `with tasks = Tasks()` の本体が値を返すと、残っているタスクは開始順に割り込まれ、`Tasks` の `release` はすべてのタスクが（自身の `release` を含めて）アンワインドし終えるまで待ちます。
- いずれかのタスクが失敗する（`fail` または欠陥）と、兄弟タスクが開始順に割り込まれ、その後に本体へ次の中断点で失敗が届けられます。すべてのタスクがアンワインドした後、`with` はその失敗で終了します。複数のタスクが失敗した場合は最初の失敗が結果になり、残りはノート（`note: another task also failed: <cause>`）として表示されます。
- グループは本体が終わったとき、またはタスクが失敗したときに閉じます。閉じたグループに対して `start` を呼ぶと欠陥（`tasks were used after they closed`）になります。
- `Task[A]` は `@external pub type Task[A] uses Tasks` として宣言された*ケイパビリティ束縛型*（`[type.rules]`）です。グループのケイパビリティを型に記録しているため、`Task[A]` はグループの `with` の外へ出られません。
- `Tasks()` の `E` と `R` はその中で開始されたタスクから推論され、`with` の*外側*で確定します（`[task.group]`）。そのため次の性質が成り立ちます。
  - タスクは自分自身が属する `Tasks()` のケイパビリティ（および無名の `Tasks`）を使えません（E4405）。したがってタスクは兄弟タスクを開始したり同じグループの `Task` を `join` したりできません。タスクの `join` は本体が行うか、タスク側が独自の `Tasks()` を開く、`Queue` を通じて本体に依頼する、あるいは外側の `Tasks()` を使います。
  - 呼び出し元のグループでタスクを開始する補助関数は、集合型パラメータ `E`・`R` を持つケイパビリティパラメータを取り、自身のタスクが要するエフェクトを列挙します（`fn crawl[E, R](tasks: use Tasks[E, { Http, R }], url: String) -> ()`）。より大きい `E` や `R` を持つグループはより小さい要件を満たします。
  - `with tasks = Tasks()` の*内側*でエフェクトを提供しても、そのグループのタスクには届きません。

```emel
import Std.Console.{Console, SystemConsole}
import Std.Task.{Tasks}

fn main() {
  with tasks = Tasks() {
    with SystemConsole {
      tasks.start(|| {
        console <- Console
        console.print_line("hi")
      })
    }
    ()
  }
}
```

```console
$ emela check
error[E4301]: effect `Console` is not provided in `main`
    ╭─[ src/main.emel:7:7 ]
    │
  7 │ ╭─▶       tasks.start(|| {
    ┆ ┆
 10 │ ├─▶       })
    │ │
    │ ╰───────────────
────╯
   = note: tasks get their handlers from outside the `with` of their group, so `with` inside it does not reach them
   = help: provide it with `with` outside the group

1 error
```

ハンドラがグループ内のすべてのタスクより長く生きるよう、`SystemConsole` を `Tasks()` の外側（または同じ `with` 内の `tasks = Tasks()` より前）へ移してください。

## コンビネータ

日常的なコードのほとんどは `Tasks()` を直接開く必要はありません。`Std.Task` は `Tasks` と `Queue` の上に、純粋な Emela コードで 5 つのコンビネータを構築しています（`[task.combinators]`）。

| 関数 | 動作 |
|---|---|
| `Task.both(f, g)` | 型が異なってもよい 2 つの関数を並行実行して `(A, B)` を返す |
| `Task.all(fs)` | パラメータなしの関数の `List` を並行実行し、元の順序で結果を集める |
| `Task.map(xs, f)` | 各要素に `f` を並行適用し、元の順序で結果を集める |
| `Task.race(fs)` | 最初に終わった結果（またはエラー）を返し、残りに割り込む |
| `Task.timeout(ms, f)` | `Clock` 上で `ms` ミリ秒以内に `f` が終われば `Some(a)`、そうでなければ `f` に割り込んで `None` を返す |

いずれのコンビネータも `R` に `Async` を足しません。`both`・`all`・`map`・`race` は渡した関数のエフェクトそのままの `uses { R }`、`timeout` は `uses { Clock, R }` です。

```emel
import Std.Clock.{Clock, TestClock}
import Std.Instant
import Std.State.{State}
import Std.Task

fn slow(label: String, ms: Int) -> String uses { Clock } {
  clock <- Clock
  clock.sleep(ms)
  label
}

fn main() {
  start = Instant.from_unix_milliseconds(0)
  (summary, _) = State.run(start, || {
    with TestClock {
      pair = Task.both(|| slow("a", 50), || slow("b", 30))
      mapped = Task.map([10, 30, 20], |ms| slow("#{ms}ms", ms))
      winner = Task.race([|| slow("slow", 100), || slow("fast", 20)])
      timed = Task.timeout(50, || slow("late", 200))
      (pair, mapped, winner, timed)
    }
  })
  dbg(summary)
  ()
}
```

```console
$ emela run
(("a", "b"), ["10ms", "30ms", "20ms"], "fast", None)
```

`Task.timeout` は `Clock` エフェクトを使うため、`TestClock` の下では仮想時刻で動作し一瞬で完了します。

## `Task.Background`

監査ログの書き出しやバックグラウンドの後処理のように、結果を待たない作業を起動したいときは `Task.Background` を使います（`[task.background]`）。

- ケイパビリティの型は `use Spawn[E, R]` で、`bg.start(f)` は `()` を返す関数を取ります。
- `Tasks()` と同じく `Task.Background` の `E` と `R` も `with` の外側で確定するため、タスクは自分自身が属する `Background` ケイパビリティを使えません。
- `Tasks()` と異なり、バックグラウンドは決して閉じません。`bg.start(f)` はそのケイパビリティがスコープにある場所（本体内、他タスクの失敗後、および同じ `with` 内の後続項目の `release` が終わるまで）ならいつでも呼べ、欠陥になることはありません。
- 本体が終了しても（正常終了でもエラーでも）、`Background` はタスクに割り込みません。その `release` はすべてのタスクが完了するまで待機します。
- バックグラウンドタスクが失敗しても、兄弟タスクや本体は走り続けます。代わりに、そのタスクがアンワインドした後で、そのタスク内で `on_failure: fn(Cause[E]) -> () uses { R }` が呼ばれます。`on_failure` の `E` は空でなければならず、`on_failure` 内の欠陥は `release` の欠陥と同様に扱われます。
- バックグラウンドタスクが割り込まれるのは、`Task.Background` の `with` 自体が外側から割り込まれたときだけです（その場合 `on_failure` は呼ばれません）。

## `Exit.attempt` と `Cause`

タスク内や境界での失敗は、`Exit[A, E]`（`Success(A)` または `Failure(Cause[E])`）と不透明型 `Cause[E]` で表されます（`[task.cause]`）。

- 原因の種類（`Cause.kind`）は 2 つあります。`Fail`（`fail` 由来、`E` で追跡される）と `Die`（欠陥由来）です。割り込みは原因ではなく、値として受け取られることはありません。
- `Exit.attempt(f)` は（新しいタスクを開始せず）その場で `f` を実行し、`Fail` と `Die` の両方を `Failure(cause)` として捕捉します。欠陥を値として観測できる境界ですが、自身のタスクへの割り込みは捕捉せず、アンワインド中には `Die` も捕捉しません。
- Emela には「`E` のいずれか」を表す共用体値型がないため、`Cause[E]` からエラー値を直接取り出すことはできません。`Cause.kind` や `Cause.to_string` で調べるか、`Cause.raise(cause)` で再度発生させて `escape` で具体的なエラーとして処理します。

```emel
import Std.Cause
import Std.Console.{Console, SystemConsole}
import Std.Exit
import Std.Exit.{Failure, Success}
import Std.Task

error Missing(key: String) derive Show

fn lookup(key: String) -> String fails Missing {
  if key == "ok" { "found" } else { fail Missing(key:) }
}

fn main() {
  with SystemConsole {
    console <- Console
    with bg = Task.Background(
      on_failure: |cause| console.print_line("bg failed: #{Cause.to_string(cause)}"),
    ) {
      bg.start(|| {
        _ = lookup("nope")
        ()
      })
      console.print_line("main body done")
    }

    Exit.attempt(|| lookup("missing")) match {
      Success(v) -> console.print_line("got #{v}")
      Failure(cause) -> {
        console.print_line("kind=#{Cause.kind(cause)} msg=#{Cause.to_string(cause)}")
        recovered = Cause.raise(cause) escape {
          Missing(key:) -> "fallback for #{key}"
        }
        console.print_line(recovered)
      }
    }

    Exit.attempt(|| panic("bug")) match {
      Success(_) -> ()
      Failure(cause) -> console.print_line(
        "kind=#{Cause.kind(cause)} msg=#{Cause.to_string(cause)}",
      )
    }
  }
}
```

```console
$ emela run
main body done
bg failed: error: Missing(key: "nope")
kind=Fail msg=error: Missing(key: "missing")
fallback for missing
kind=Die msg=defect: bug
```

バックグラウンドタスクが走る前に `"main body done"` が出力されている点に注目してください。`bg.start` はタスクをキューに積み、`with bg = Task.Background` が `release` に入って待機した時点でそのタスクが実行されました。

## 割り込みと枯渇

Emela は、不要になったコードを*閉じる*ことと、誰も前進できなくなった*枯渇*（exhaustion）を明確に区別します（`[task.interrupt]`、`[dyn.suspend]`）。

### 割り込み（クローズ）

ハンドルを指定して単一のタスクに割り込む関数はありません。割り込みは構造からだけ生じます。すなわち `Tasks()` の本体の終了、`Tasks()` の兄弟タスクの失敗、`Generator` のクローズ（第 12 章）、枯渇した `with` が中身を閉じること（後述）、あるいは外側の `with` への割り込みです。特定のタスクを任意のタイミングで止めたい場合は、専用の `Tasks()` で開始してその `with` を抜けるか、停止合図として `Queue` を閉じます。

- 割り込みは対象タスクの次の中断点で効力を発揮します。すでに答えが返っている待ちは先に結果を返すため、`Queue` から取り出した値・受理された `offer`・取得した `Semaphore` の許可が失われることはありません。
- その地点からタスクはアンワインドし、内側から外側の順にすべての `release` を実行します。
- `release` の実行中は（局所枯渇を除き）タスクに割り込みはかかりません。届いた割り込みはその `release` が終わった直後に効きます。
- `escape` も `Exit.attempt` も割り込みを握り潰すことはできません。アンワインドの途中で `escape` を通過しても、次の中断点で再び割り込まれます。

### 枯渇（デッドロックとホスト未完了）

走れるものが何もなく、待っているものを起こせるものもない状態は*枯渇*（exhaustion）であり、**欠陥**になります（`[dyn.suspend]`、`[dyn.defect]`）。

- **局所枯渇（`deadlock`）。** 各 `with` はその内側のコード（自身の `init`・`release`・本体、内部で作られた `Tasks()`・`Task.Background` のタスク、内部で作られた `Generator` の本体）を監視します。そのすべてが待機状態にあり、しかも各自が待っている相手がその `with`（またはさらに内側の `with`）で作られたものだけである場合、ケイパビリティは `with` の外へ出られないため（`[effect.escape]`）外側から起こす手段はあり得ません。この条件を満たす最も内側の `with` は、外側で何が動いているかに関わらず直ちに中身を閉じ、`deadlock` 欠陥で終了します。
- **大域枯渇。** `@external suspend fn` の呼び出しがまだ待っている状態で、ホストから「これ以上完了は届かない」と報告された場合、待っている各呼び出しが待ち始めた順に ``the host will not complete `f` ``（外部関数名付き）という欠陥で終了します。
- **仮想時刻は枯渇しない。** `TestClock` の待機は他に走れるものがなくなったときに時刻を進めるため、枯渇にはなりません（`[effect.state]`）。

```emel
import Std.Queue.{Queue, QueueClosed}
import Std.Task.{Tasks}

fn main() -> () fails QueueClosed {
  with a = Queue[Int](capacity: 1), b = Queue[Int](capacity: 1), tasks = Tasks() {
    t = tasks.start(|| {
      x = a.take()
      b.offer(x)
    })
    _ = tasks.start(|| {
      y = b.take()
      a.offer(y)
    })
    t.join()
  }
}
```

```console
$ emela run
defect: deadlock
  note: the body waits in `join`
  note: a task waits in `take` of `a`
  note: a task waits in `take` of `b`
$ echo $?
101
```

欠陥メッセージには待ち始めた順で最大 10 件の待機箇所（操作名と項目名、停止中のジェネレータなら `` `yield` ``）が列挙されるため、どこで詰まっているかがひと目で分かります。一方、上の `main` で `t.join()` を書かなければ本体が即座に終わり、`Tasks()` が 2 つのタスクを閉じて終了コード 0 で終わります。それは枯渇ではなくクローズだからです。

## `Semaphore` と `Queue`

タスク間を調整する 2 つの組み込みハンドラも、`Tasks()` と同じく `with` にスコープされており、`Async` を要求しません（`[task.semaphore]`、`[task.queue]`）。

- `Semaphore(permits: n)` は同時実行数を `n` 個の許可に制限し、待ち始めた順に許可を配ります。許可はハンドラメンバ（`Permits(n:)` は確保できるまで中断し、`TryPermits(n:)` は `n` 個空いていて待機中タスクがいないときだけ取得、そうでなければ `NoPermits` で失敗）なので、正常終了・エラー・欠陥・割り込みのいずれでも `release` によって自動的に返却されます。手軽なラッパーとして `Semaphore.with_permit`／`with_permits` と `try_with_permit`／`try_with_permits` があります。`available()` はその瞬間の空き許可数を返すだけで、後続の取得とはアトミックではありません。
- `Queue[A](capacity: c)` は容量制限付きの FIFO チャネルです。満杯の間は `offer(v)` が待ち、空の間は `take()` が待ちます。`try_offer` と `try_take` は中断せず、`size()` と `is_closed()` で状態を調べられます。`close()` で閉じると残っている要素が取り出された後、以降の `offer`（および空になった後の `take`）は `QueueClosed` で失敗します。送信待ちも受信待ちも FIFO 順に処理され、割り込まれた `offer` は要素を追加しません。`Queue(capacity: 1)` は（`Task.race` が最初に終わったタスクを受け取るのと同じく）タスク間の 1 回限りの受け渡しにもそのまま使えます。

```emel
import Std.Clock.{Clock, TestClock}
import Std.Console.{Console, SystemConsole}
import Std.Instant
import Std.Queue.{Queue, QueueClosed}
import Std.Semaphore
import Std.Semaphore.{Semaphore}
import Std.State.{State}
import Std.Task
import Std.Task.{Tasks}

fn main() {
  start = Instant.from_unix_milliseconds(0)
  with SystemConsole {
    console <- Console
    (_, _) = State.run(start, || {
      with TestClock {
        # Queue(capacity: 1)：1 回限りの受け渡し
        with ready = Queue(capacity: 1), tasks = Tasks() {
          _ = tasks.start(|| {
            clock <- Clock
            clock.sleep(10)
            _ = ready.try_offer(8080)
            ()
          })
          port = ready.take() escape {
            QueueClosed -> panic("never closed")
          }
          console.print_line("listening on #{port}")
        }

        # Semaphore：同時実行数の制限
        with limit = Semaphore(permits: 2) {
          results = Task.map([1, 2, 3, 4], |id| {
            Semaphore.with_permit(limit, || {
              clock <- Clock
              clock.sleep(10)
              id * 10
            })
          })
          console.print_line("results: #{results}")
        }

        # Queue：クローズ付き有界 FIFO
        with jobs = Queue(capacity: 2), tasks = Tasks() {
          _ = tasks.start(|| {
            List.each(["a", "b", "c"], |item| jobs.offer(item))
            jobs.close()
          })
          loop drain() {
            item = jobs.take()
            console.print_line("job: #{item}")
            drain()
          } escape {
            QueueClosed -> console.print_line("queue closed")
          }
        }
      }
    })
  }
}
```

```console
$ emela run
listening on 8080
results: [10, 20, 30, 40]
job: a
job: b
job: c
queue closed
```

`Queue` の型引数はケイパビリティの使い方から推論されるほか、明示的に書くこともできます（`Queue[String](capacity: 2)`）。`Semaphore` と `Queue` はそれぞれの `with` のケイパビリティであるため、それらを使うタスクは必ずその `with` の内側（または同じ `with` 内で後ろ）に置かれた `Tasks()` や `Task.Background` に属することになり、スコープ終了後に使われることはありません。

ジェネレータ（第 12 章）とタスクはそのまま組み合わせることもできます。`Generator` 本体の中で開始したタスクからジェネレータの `Yield` ケイパビリティに対して `out.yield(v)` を呼べば、生成された値が順番に待ち行列に入り、ジェネレータが閉じられるまで兄弟タスクも走り続けます（`[api.std.generator]`）。

## まとめ

- 中断を示すのは宣言（`suspend fn`、`suspend handler`、`@external suspend fn`）だけです。関数・呼び出し・ハンドラの実装には `suspend` も `resume` 引数も書きません。
- `Async` を要するのは `@external suspend fn` だけであり、`Tasks`・`Task.Background`・`Semaphore`・`Queue`・`Generator` は `Async` を要求しません。`R: Immediate` は中断してはならない場所での中断を静的に禁止します。
- タスクは単一スレッド上の協調ファイバとして、公平性の自動 yield なしの FIFO 順で動きます。タスクは待つか終わるまで走り続け、中断し得る呼び出しを含まない区間はアトミックに実行されます。
- すべてのタスクは `Tasks()`（終了時に残りを割り込み、失敗時に兄弟を止め、終了・失敗で閉じ、タスクが自分自身の `Tasks` ケイパビリティを使うことを禁止する）または `Task.Background`（タスク完了を待ち、閉じず、失敗を `on_failure` へ渡す）の中で動きます。
- `Task.both`・`all`・`map`・`race`・`timeout` は `Tasks` と `Queue` の上に純粋な Emela で書かれた定番の並行パターンを提供します。
- `Exit.attempt` は割り込みを捕捉せずに `Fail` と `Die` を不透明型 `Cause[E]` を持つ `Exit[A, E]` 値へ変換します。
- 不要なコードを閉じる操作は割り込み（`interrupted`）になり、誰も起こせない待ち状態は枯渇という欠陥（局所 `deadlock` または大域ホスト未完了）となって待機箇所が一覧表示されます。
- `Semaphore` と `Queue` は同時実行数制限、有界 FIFO チャネル、1 回限りの受け渡しのためのスコープ付きハンドラです。

第 14 章では、データ、`opaque`、トレイト、エフェクト、ケイパビリティを組み合わせて、合成によってプログラムを設計する方法を見ていきます。
