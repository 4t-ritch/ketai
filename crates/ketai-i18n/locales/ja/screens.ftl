# Screens and popups (ui.rs)

## Shared

track-count = { $count } 曲
duration-minutes = { $minutes }分
duration-hours-minutes = { $hours }時間{ $minutes }分
section-songs = 曲
section-playlists = プレイリスト
playlists-none = プレイリストはありません
now-nothing = 再生中の曲はありません
now-playing-heading = 再生中

## Add to playlist popup

add-title = プレイリストに追加
add-again-title = もう一度追加しますか？
add-already-in = この曲はすでに「{ $name }」にあります。
add-anyway = それでも追加する
add-skip = 追加しない
add-hints = ⏎ 追加 · x 削除 · c 新規 · esc 閉じる

## Devices popup

devices-title = デバイスに接続
devices-none = なし
devices-current = 現在のデバイス
devices-other = その他のデバイス
devices-follows-default = デフォルトに従う: { $name }
devices-no-server = 利用できるサウンドサーバーがありません
devices-hints = ⏎ 接続 · ↑↓ 選択 · esc 閉じる

## Folders popup

folders-title = ライブラリのフォルダ
folders-empty = フォルダはまだありません。a で追加できます。
folders-add-label = 追加:
folders-remove-confirm = { $path } とその曲をインデックスから削除しますか？  y 確定 · esc キャンセル
folders-scanning = スキャン中… { $done } / { $total }
folders-hints-input = ⏎ 追加 · esc キャンセル · ~ はホームフォルダ
folders-hints = a 追加 · x 削除 · s これをスキャン · S すべてスキャン · esc 閉じる

## Quick search

palette-actions = アクション
palette-song-hints = ⏎ 再生  ⇥ キュー
palette-hints = ↑↓ 選択 · ⏎ 実行 · esc 閉じる

## Now playing and queue

now-pick-something = ライブラリ (3) か検索 (4) で曲を選んでください
now-favorite = お気に入り
now-add-to-playlist = プレイリストに追加
now-up-next = 次の曲
queue-heading = キュー
queue-shuffle = シャッフル再生
queue-repeat = 最後まで再生したら繰り返す

## Lyrics

lyrics-translation = 翻訳
lyrics-romanized = ローマ字
lyrics-original = 原文
lyrics-off = オフ
lyrics-mode-classic = クラシック
lyrics-mode-karaoke = カラオケ
lyrics-mode-karaoke-unavailable = カラオケ（利用不可）
lyrics-layer = レイヤー
lyrics-offset = オフセット
lyrics-mode = モード
lyrics-loading = 歌詞を読み込み中…
lyrics-none = この曲には歌詞がありません
lyrics-none-hint = 音声ファイルと同じ名前の .lrc、.ttml、.txt を追加してください

## Library

library-title = ライブラリ
library-playlists-chip = プレイリスト
library-no-playlists = プレイリストなし
library-create-hint = c で作成 · g グループ · m 移動 · i 画像
library-switch-view = h / l で表示を切り替え
library-unknown = 不明
library-all-songs = すべての曲
library-hints = ⏎ 再生 · a キューに追加 · h/l 表示 · esc 戻る
table-title = タイトル
table-album = アルバム
table-year = 年
playlist-new-name = 新しいプレイリストの名前
playlist-new-hints = ⏎ 作成 · esc キャンセル
playlist-heading = プレイリスト
playlist-hints = ⏎ 再生 · a キューに追加 · x 削除 · esc 戻る

## Search

search-empty = 入力してライブラリを検索
search-empty-hint = タイトル、アーティスト、アルバム、ファイル名から検索します
search-searching = 検索中…
search-no-results-hint = 曲が見つからない場合は、クイック検索 (/) からフォルダをスキャンしてください
search-best = トップの結果
search-song = 曲
search-play = 再生
search-local = ローカルライブラリ内

## Service screen and header

header-disconnected = ketaid 未接続

## Tabs, library views, palette actions and search filters
tab-now-playing = 再生中
tab-lyrics = 歌詞
tab-library = ライブラリ
tab-search = 検索
view-playlists = プレイリスト
view-songs = 曲
view-artists = アーティスト
view-albums = アルバム
view-folders = フォルダ
view-years = 年
view-genres = ジャンル
palette-devices = オーディオ出力を変更…
palette-scan-all = ライブラリ全体をスキャン
palette-lyrics-layers = 歌詞: レイヤーを選択…
palette-folders = ライブラリのフォルダ…
palette-keys = キーボードショートカットを表示…
palette-rescan-lyrics = 歌詞: 再検索
filter-all = すべて
filter-songs = 曲
filter-playlists = プレイリスト
filter-local-files = ローカルファイル

## Language popup
palette-language = 言語を変更…
notice-language-not-saved = 言語を保存できませんでした: { $error }
language-title = 表示言語
language-auto = 自動（システム: { $name }）
language-hints = ↑↓ 選択 · ⏎ 適用 · esc 閉じる

## Generated lyrics folder
palette-lyrics-dir = 歌詞フォルダ…
lyrics-dir-title = 生成された歌詞のフォルダ
lyrics-dir-using = 使用中:
lyrics-dir-none = なし
lyrics-dir-ok = 正常です: 生成された歌詞はここに保存されます。
lyrics-dir-hint = config.toml の [lyrics] dir で変更できます。ファイルは ketai が自動で移動します。
lyrics-dir-error-not-writable = { $configured } に書き込めません。{ $using } を使用します
lyrics-dir-error-not-found = { $configured } を作成できません。{ $using } を使用します
lyrics-dir-error-no-space = { $configured } に空き容量がありません。{ $using } を使用します
lyrics-dir-error-move-conflict = { $configured } に既に存在するファイルがあり、元のフォルダに残しました
lyrics-dir-error-default-not-writable = 書き込める歌詞フォルダがありません: ローマ字化はこのセッションのみ有効です

## Japanese dictionaries
palette-dictionaries = 辞書…
dict-title = 日本語ローマ字化の辞書
dict-loading = 読み込み中…
dict-status-missing = 未インストール
dict-status-preparing = 準備中…
dict-status-downloading = ダウンロード中
dict-status-paused = 一時停止中
dict-status-resuming = 再開中…
dict-status-cancelling = キャンセル中…
dict-status-downloaded = ダウンロード完了 (検証済み)
dict-status-building = コンパイル中…
dict-status-unloading = 削除中…
dict-status-installed = インストール済み
dict-status-broken = 破損: 再ダウンロードしてください
dict-status-failed = 失敗
dict-key-select = 選択
dict-key-install = ダウンロード
dict-key-redownload = 再ダウンロード
dict-key-install-local = ローカル zip をインストール
dict-key-pause = 一時停止
dict-key-resume = 再開
dict-key-cancel = キャンセル
dict-key-remove = 削除
dict-key-close = 閉じる
dict-error-network = 接続が切れました: ダウンロードは一時停止中です。p で再開します
dict-error-no-local-zip = 辞書フォルダーに zip がありません
dict-tradeoff-unidic-2-1-2 = 軽いが精度は低め: ダウンロード・ディスク・メモリがずっと小さい。新語や固有名詞の読みは弱い。
dict-tradeoff-unidic-3-1-1 = 精度は高いが重い: 漢字や新語の読みが良い。容量は約3.5倍。
dict-sizes = ダウンロード { $download } · ディスク { $disk } · ローマ字化中のRAM { $ram }
dict-manual = 手動でインストールするには、公式の zip を { $dir } に置いて m を押してください。
dict-local-zip = フォルダーに zip があります: m を押してインストール
dict-error-hash-mismatch = ファイルが公式のものと一致しません (SHA-256)。削除しました
dict-error-no-space = ディスクの空きがありません
dict-error-not-writable = 辞書フォルダに書き込めません
dict-error-build-failed = zip から辞書を準備できませんでした
dict-error-load-failed = 辞書を読み込めません
dict-error-outdated = 別のバージョンの ketai の辞書です: 再インストールしてください
dict-error-io = ディスクエラー

## Dictionary in use
dict-key-use = 使用する
dict-in-use = 使用中
notice-dictionary-not-saved = 辞書の選択を保存できませんでした: { $error }

## Dictionaries popup, short trade-offs
dict-short-unidic-2-1-2 = 軽いが精度は低め
dict-short-unidic-3-1-1 = 精度が高いが重い

## Romanization toggle
lyrics-romanization = ローマ字
lyrics-yes = オン

lyrics-paste-title = 歌詞を追加
lyrics-paste-empty = ターミナルの貼り付けショートカット（例: ctrl+shift+v）で歌詞をここに貼り付けてください。TTML、LRC、またはテキスト。
lyrics-paste-replace = この曲にはすでに歌詞があります。保存すると、貼り付けた歌詞が現在の歌詞（ローマ字表記と翻訳も含む）を置き換えます。
lyrics-paste-showing = { $from }–{ $to } 行 / 全 { $lines } 行
lyrics-paste-hints = ⏎ 保存 · ↑↓ スクロール · ⌫ 消去 · esc キャンセル

# Sincronizar con el telefono
sync-title = スマホと同期
sync-empty = まだ選べるものがありません。ライブラリにフォルダーを追加するか、プレイリストを作成してください。
sync-folders = フォルダー
sync-playlists = プレイリスト
sync-phone = スマホが接続しました（{ $peer }）
sync-waiting = スマホを待っています… ketai でコードを読み取ってください
sync-progress = { $files } 曲ダウンロード済み（{ $mb } MB）
sync-port-fallback = ポート 47800 が使用中でした。ファイアウォールでこのポートがブロックされる可能性があります
sync-closed = p でスマホが読み取るコードを表示します（同じ Wi-Fi）。ケーブルなら ketai sync --usb。
sync-too-small = QR コードを表示するにはターミナルを大きくしてください。
sync-saved = 選択を保存しました
palette-sync = スマホと同期…
sync-showing = { $from }–{ $to } / { $total }
sync-from-pc = この PC
sync-to-phone = スマホ
sync-folders-in = { $dir } のフォルダー
sync-key-space = スペース
sync-key-mark = 選択
sync-key-save = 保存
sync-key-show-qr = QR を表示
sync-key-new-qr = 新しい QR
sync-key-stop = 共有をやめる
sync-key-close = 閉じる
sync-key-close-sharing = 閉じる（共有は続く）
group-count = グループ · { $count } 件
group-new-name = 新しいグループの名前
playlist-image-path = 画像のパス (jpg, png, webp・正方形に切り抜き)
library-moving = 移動中 · ⏎ ここに置く · esc キャンセル
