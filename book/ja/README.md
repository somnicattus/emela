# プログラミング言語 Emela

最初のプログラムからホストとの境界まで Emela を学べる入門書です。[`spec/`](../../spec/README.md) で仕様が定められている 0.30 系の言語について解説します。

本書は参考情報（非規範的）です。本書と仕様の記述が食い違う場合は仕様が正しく、本書の側を修正するものとします。

## 本書の構成

- **言語を 1 本の道筋で学びます。** 各章は前の章の内容を土台として順に積み上がっています。すでに一部の概念を知っている読者は、別の本を読む代わりに下記の読書ガイドを使って先に進めます。
- **言語の 2 つのレベルが最初の 2 部に対応します。** 第 I 部ではアプリケーションを書く人が使う機能を扱い、第 II 部ではライブラリやランタイム境界を書く人が使う機能を扱います（`[intro.layers]`）。第 I 部は第 II 部に依存しません。
- **エフェクトとハンドラが中心にあります。** リソース、ジェネレータ、構造化並行性、インターフェースを用いた設計、外部関数はいずれもハンドラから構築されるため、それらを定義する章の後に配置されています。

## 目次

リンクのない章はまだ執筆されていません。

[はじめに](00-introduction.md)：3 つの柱と変わらない前提、2 つのレベル、Emela のインストール、JS と WASM での最初のプログラムの実行とテスト、本書の読み方。（`[intro]`）

### 第 I 部　日常の Emela

1. [データ](01-data.md)：基本型、`type`、`enum`、タプル、型パラメータ、`const`、`derive` の使い方。（`[data]`、`[trait.derive]`）
2. [関数と式](02-functions.md)：`fn`、引数の名前、型パラメータ、ブロックと束縛、演算子、`if`、`match` とパターン、実験的機能 `ensure`。（`[fn.decl]`、`[fn.args]`、`[fn.block]`、`[fn.operator]`、`[fn.if]`、`[fn.match]`、`[fn.ensure]`）
3. [値としての関数](03-functions-as-values.md)：関数を渡す、無名関数とそのキャプチャ、関数型、パイプ `|>`、メソッド呼び出し `x.f(a)`、ローカル関数。（`[fn.decl]`、`[type.fn]`、`[fn.pipe]`、`[type.rules]`、`[fn.local]`）
4. [値を変えない繰り返し](04-repetition.md)：リストを走査する関数、`List.fold`、再帰、末尾呼び出しの保証、`loop` 式、リストの構築、イミュータビリティ。（`[fn.loop]`、`[api.list]`、`[dyn.memory]`）
5. [エラー](05-errors.md)：`error`、`fail`、`fails` 節、`escape`、引数として渡す関数のエラー、`Option` とエラーの使い分け、`main` に到達したエラー、欠陥。（`[error]`、`[dyn.error]`、`[lib.api-rules]`）
6. [エフェクトを使う](06-using-effects.md)：エフェクトエイリアス `x <- E` と操作、`uses`、`with`、ホストエフェクト `Io`、標準ライブラリのハンドラとレイヤ `Platform()`・`Process()`、ハンドラの差し替え、関数値のエフェクト、待機する呼び出し。（`[effect.use]`、`[effect.with]`、`[effect.host-access]`、`[lib.layers]`）
7. [モジュールとパッケージ](07-modules.md)：モジュールとしてのファイル、`import`、`pub`、`opaque`、Pome、依存関係とロック、`@external` の許可、ライブラリのバージョン検査。（`[module]`、`[pome.overview]`、`[cmd.pome]`）
8. [テスト](08-testing.md)：`@test`、`assert` とそのレポート、失敗のテスト、`State.run` 内のテストハンドラ、仮想時刻、テストルート、`emela test`。（`[test]`、`[cmd.test]`、`[api.test-handlers]`）

### 第 II 部　基盤

9. [トレイト](09-traits.md)：`trait`、`impl`、仮引数パターンと `by` による委譲、境界、`derive` の詳細。（`[trait]`）
10. [エフェクトとハンドラを定義する](10-effects-and-handlers.md)：`effect`、フィールドと状態を持つ `handler`、`with` 項目の括弧、名前付き `with` 項目とケイパビリティ型 `use E`、`captures(H)`、ハンドラメンバ、パラメータとハンドラメンバを持つ `layer`、`Io` と `External`、`State`、ケイパビリティが漏洩できない理由。（`[effect]`、`[effect.layer]`、`[effect.host-access]`）
11. [リソースのライフタイム](11-resources.md)：`init` と `release`、`with` のスコープ、失敗時の解放、解放の順序。（`[effect.handler]`、`[dyn.with]`、`[dyn.memory]`）
12. [ジェネレータと `for`](12-generators.md)：`for` と `break`、`Std.Seq`、`Yield` と `Generator`、`for` の展開、クローズと `release`、局所枯渇。（`[fn.loop]`、`[api.std.generator]`、`[api.std.seq]`、`[dyn.suspend]`）
13. [中断と構造化並行性](13-concurrency.md)：`resume` のない `suspend fn` 操作、`Async` と `Immediate`、公平性のための自動 yield がない FIFO 順の協調ファイバ、`Tasks` と `Task.Background`、コンビネータ、`Exit.attempt` と `Cause`、割り込みと枯渇（`deadlock` とホスト未完了）、`Semaphore` と `Queue`。（`[effect.decl]`、`[effect.async]`、`[type.effect-bound]`、`[task]`、`[dyn.suspend]`）
14. [合成による設計](14-composition.md)：`opaque` による内部表現の隠蔽、インターフェースとしてのトレイト、インターフェースとしてのエフェクトとその実装としてのハンドラ、名前付き項目や転送ハンドラによる役割の分離、パラメータ付きレイヤによる配線、フィールドに保持したケイパビリティへの `by` による委譲。
15. [型が排除するもの](15-what-types-rule-out.md)：`E` と `R`（`Io`・`Async`・`External`・ホスト種別を含む）が記録するもの、`E` と `R` の包含関係、`Immediate` と `Pure`、漏洩できないケイパビリティ（`captures(H)`）、網羅性。（`[type]`、`[effect.host-access]`、`[effect.host-kind]`）

### 第 III 部　ホストとターゲット

16. 1 つのプログラム、3 つのターゲット：仕様が JS・WASM・ネイティブ間で同一に定めているもの、実装定義のもの、`EMELA_CC_ARGS`、各ターゲットでの枯渇、各ターゲットがまだサポートしていないもの。（`[target]`）
17. 外部関数：`@external`、`pure fn`、ホスト型、境界型、`Io` と `External`、`Async`、`@export` とエントリアダプタ、`Rootstock`。（`[ext]`、`[effect.host-access]`、`[effect.external]`）
18. Emela のコンパイル方法：特殊化と単相化、ステートマシンとジェネレータ、参照カウント。この章は現在の実装を説明するものであり、言語の保証ではありません。（`[target.impl-hint]`）

### 第 IV 部　ツール

19. リファレンスとしてのコマンド（`emela compiler` を含む）、Pome、フォーマッタ、テストランナー、プロファイラ、言語サーバー。各ツールは第 I 部で最初に使う箇所でも紹介しています。（`[cmd]`、`[cmd.compiler]`、`[pome.overview]`、`[fmt]`、`[cmd.test]`、`[lsp]`）

### 付録

- A. 他の言語から来た方へ：Java、Haskell、Rust、Gleam、ZIO と Effect-TS、Koka・OCaml 5・Effekt、`async` と `await` のある言語、ターゲットとしての C・WASM・JS、似た目的を持つ言語。各ガイドではデータ、エラー、エフェクト、中断と並行性を取り上げます。
- B. Emela にない機能とその理由。（`[intro.premises]`、`[error.not]`、`[type.not]`、`[trait.not]`）
- C. 各章が依拠する仕様セクションの索引。

## 読書ガイド

| 知っている言語・環境 | すでに馴染みがある点 | Emela で新しい点 | 読む箇所 |
|---|---|---|---|
| Java | インターフェース、依存性注入、検査例外 | ケースで定義するデータ、`while` や変数を書き換えるループなし（`for` はジェネレータを走査する）、クラスや継承なし | はじめに、第 I 部すべて、次に 12〜14 章 |
| Haskell | 代数的データ型、クロージャ、型クラス | モナドの代わりのエフェクト、ホストアクセスを表す `Io`、高カインド型なし、戻り値型の外にあるエラー（デフォルトでは `Result` なし、実験的機能 `option-error-operators` で局所変換を追加） | はじめに、5、6 章、第 II 部、付録 B |
| Rust | データを持つ enum、`match`、トレイトと `derive`、`Option` | 戻り値型の外にあるエラー（デフォルトでは `Result` や `?` なし、実験的機能 `option-error-operators` で局所変換を追加）、所有権や借用なし、可変変数なし、エフェクト | はじめに、4〜6 章、9〜13 章、18 章 |
| Gleam | イミュータブルな値、`while` や変数を書き換えるループなし、パイプ、カスタム型、JS ターゲット | 戻り値型の外にあるエラー、エフェクトとハンドラ、トレイト、ジェネレータと `for` | はじめに、5、6、9、10、12、13 章 |
| JavaScript, TypeScript, Python, C#, Kotlin, Swift | `async`/`await` や `suspend fun`、ジェネレータ、Promise、キャンセル | 関数や呼び出しに印のない中断、型付きエラー、エフェクト | はじめに、第 I 部すべて、次に 10、12、13 章 |
| ZIO, Effect-TS | 型付きのエラーと要件チャネル、レイヤ、ファイバ | ダイレクトスタイル、言語機能としてのハンドラ | はじめに、5、6 章、10〜13 章 |
| Koka, OCaml 5, Effekt | エフェクトハンドラ | ユーザー定義ハンドラに継続や `resume` がない（代わりに組み込みの `Generator` と `Tasks`）、エフェクトとは分離されたエラー、`init` と `release`、ホストアクセスの `Io`、漏洩できないケイパビリティ | はじめに、5 章、10〜13 章、18 章 |
| ターゲットとしての C, WASM, JS | 出力形式、ホストインターフェース | エフェクトがホストとどう接するか | はじめに、1〜6 章、第 III 部 |

### 中断と並行性

多くの読者が抱いている待機と並行性のモデルは、他のどの要素よりも Emela のモデルと異なるため、付録 A のガイドではこれを独立して比較します。すべてのガイドの出発点となる事柄は次のとおりです。

- 非同期のための構文はありません。中断する可能性があることを示すのはエフェクト操作の宣言（`suspend fn`）、`suspend handler` メンバ、`@external suspend fn` だけで、関数シグネチャや呼び出しには何の印も付きません。関数が中断し得るかどうかは推論される `R` に表れます。
- ユーザー定義のハンドラは `suspend fn` 操作も通常の `fn` 操作と同じように値を返して実装します。`resume` 引数も露出した継続もありません。中断するものを呼ばないハンドラは `Async` を足さずにそのエフェクトを取り除き、`R` は `Immediate` のまま保たれます。ホストエフェクト `Async` を要するのは `@external suspend fn` だけで、組み込みの `Tasks`・`Task.Background`・`Semaphore`・`Queue`・`Generator` は `Async` を要しません。ホストに渡すコールバックなど、中断しては困る場所では型が `Immediate` を要求します（`pure fn` のコールバックでは `Pure`）。
- タスクは 1 つのスレッド上で協調的に切り替わるファイバ上で動き、切り替わるのはまだ結果が揃っていない待機やホストの完了待ちに入ったときのみです。公平性のための自動 yield はなく、タスクは待つまで走り続け、実行可能になったタスクは実行可能になった順に走ります。中断し得る呼び出しを含まない区間は 1 ステップとして実行されます。並列実行（パラレリズム）はなく、スレッドもロックもありません。
- タスクは `Tasks` または `Task.Background` の中でのみ開始でき、開始した `with` が終わる前に終了します。単一のタスクに割り込む関数はありません。
- 不要になったコードを閉じる操作は割り込み（`interrupted`）として働きます。一方、走れるものがなく、待っているものを起こせるものもない状態は*枯渇*（exhaustion）という欠陥（内側の `with` が局所的に検出する `deadlock`、またはランタイムが大域的に検出するホスト未完了）となり、各タスクが何を待っているかが一覧で報告されます。

| 知っている言語・環境 | そこで使うもの | Emela で注目すべき点 |
|---|---|---|
| Java | スレッド、仮想スレッド、Executor、ロック | シングルスレッドでロックなし、`with` で寿命が限定されるタスク、デッドロックを欠陥として報告 |
| Haskell | `IO`、`forkIO`、`async`、STM | モナドではなくエフェクト操作としての待機、トランザクションの代わりに中断点間のアトミックな区間 |
| Rust | `async fn`、`.await`、Future、Executor、`Send` | 関数の色分け（coloring）なし、ランタイムはプログラムの一部、スレッド間共有なし |
| Gleam | BEAM 上のプロセスとメッセージ | メールボックスを持つプロセスではなく、結果を join するタスクと `Queue` |
| ZIO, Effect-TS | ファイバ、`fork`、割り込み、スコープ、`Deferred`・`Semaphore`・`Queue` | 同じ道具立てをダイレクトスタイルで（`Tasks`・`Semaphore`・`Queue`、`Deferred` はなし）。グループ外の `fork` なし、単一ファイバへの割り込み関数なし |
| Koka, OCaml 5, Effekt | `resume` を持つハンドラとして書かれたスケジューラや非同期処理 | ユーザー定義ハンドラに `resume` なし。`Generator` と `Tasks` が組み込みの中断ハンドラ、`Async` は `@external suspend fn` 専用 |
| `async` と `await` のある言語 | Promise や Task、呼び出しごとの `await`、キャンセルトークン | `await` のない呼び出し、クローズ時の割り込みと抜ける際の解放処理の実行、欠陥としての枯渇 |

## 本書の執筆方針

- 各章は Emela 自身の言葉でルールを述べます。他言語との比較は各章ではなく付録 A にまとめます。
- 章がルールに依拠する箇所には仕様のセクション名（`[effect.handler]`）を記載し、読者が正確な文言を参照できるようにします。
- コード例は `emela fmt` の出力に一致させます。本書は `spec/` の 0.30 仕様を追従しており、実装済みの機能については現在のコンパイラで動作を確認していますが、採択済みで実装途上の 0.30 提案に関わる例は実装が入り次第検証します。特記がない限り、記載する出力は JS ターゲットでの `emela run` の出力です。
- 現在の実装と言語仕様は切り分けて記述します。現在のコンパイラの挙動について述べる文はその旨を明記します。
