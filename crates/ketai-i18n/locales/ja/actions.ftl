# Actions, keys, service and status messages

## [keys] のアクションの説明 (ビューの接頭辞なし)

action-toggle = 再生 / 一時停止
action-next = 次へ
action-previous = 前へ
action-seek-forward = 5 秒進む
action-seek-back = 5 秒戻る
action-volume-up = 音量を上げる
action-volume-down = 音量を下げる
action-mute = ミュート
action-shuffle = シャッフル
action-repeat = リピート
action-devices = 音声出力
action-folders = ライブラリのフォルダー
action-sync = スマホと同期
action-favorite = お気に入りにする
action-add-to-playlist = プレイリストに追加
action-actions = アクションとクイック検索
action-quit = 終了
action-next-tab = 次のタブ
action-prev-tab = 前のタブ
action-tab-now-playing = 再生中へ移動
action-tab-lyrics = 歌詞へ移動
action-tab-library = ライブラリへ移動
action-tab-search = 検索へ移動
action-lyrics-layer = メインのレイヤーを切り替え
action-lyrics-translation = 翻訳の表示 / 非表示
action-lyrics-offset-down = オフセット -50 ms
action-lyrics-offset-up = オフセット +50 ms
action-lyrics-mode = クラシック / カラオケ表示
action-lyrics-estimate = 単語ごとのタイミングを推定
action-queue-move-up = 選んだ曲を上へ
action-queue-move-down = 選んだ曲を下へ
action-queue-remove = 選んだ曲を削除
action-queue-add-to-playlist = 選んだ曲をプレイリストに追加
# グループ化された一覧の外では、使えるビューを付ける。
action-in-lyrics = 歌詞: { $action }
action-in-queue = キュー: { $action }

## ショートカット一覧と重複キー

keys-title = キーボードショートカット
keys-group-global = すべてのビュー
keys-group-lyrics = 歌詞
keys-group-queue = 再生中 (キュー)
keys-none = キーなし
keys-footer = Ctrl+C で常に終了。config.toml の [keys] で変更できます。
keys-scroll = { $at }/{ $total }   ↑ ↓ スクロール{"   "}
keys-close = esc 閉じる
keys-quit = q 終了
keys-space = Space
keys-dup-title = config.toml に重複したキーがあります
keys-dup-rule = 各キーは 1 つのアクションにしか割り当てられません。
keys-dup-fix = [keys] を直して保存すると、ketai は自動で再開します。
keys-dup-count = { $count } 個のアクション

## サービス画面

service-binary-at = バイナリ: { $path }
service-binary-missing = ketaid のバイナリが見つかりません
service-connected = ketaid に接続しました
service-starting = ketaid を起動中…
service-starting-detail = ユニットは有効です。応答を待っています
service-starting-hints = 自動で再試行中 · q 終了
service-not-running = ketaid サービスが動いていません
service-stopped-detail = ketaid.socket ユニットはインストール済みですが停止中{ $enabled ->
    [yes] {" "}(有効)
   *[no] {""}
} · { $binary }
service-stopped-hints = ⏎ 起動 · e 有効化 · r 再試行 · q 終了
service-not-installed = ketaid サービスがインストールされていません
service-not-installed-detail = ketaid の systemd ユニットがありません · { $binary }
service-not-installed-hints = ⏎ インストールして起動 · r 再試行 · q 終了
service-unresponsive = ketaid が応答しません
service-unresponsive-detail = プロセス { $pid } が制御ソケットに応答しません
service-unresponsive-hints = ⏎ 再起動 · r 再試行 · q 終了
service-no-systemd-detail = ユーザーの systemd がありません: 手動モードで起動します · { $binary }
service-no-systemd-hints = ⏎ 起動 · r 再試行 · q 終了
service-button-start = サービスを起動
service-button-enable = セッション開始時に常に起動
service-button-install = インストールして起動
service-button-restart = 再起動
service-working = 処理中…
service-confirm-restart = プロセス { $pid } を再起動しますか?  y 確定 · esc キャンセル
service-error-no-binary = ketaid のバイナリが見つかりません
service-error-launch = ketaid を起動できませんでした: { $error }
service-error-setsid = setsid が { $status } で終了しました
service-error-no-bus = D-Bus のセッションバスがありません
service-error-no-home = HOME が設定されていません

## 通知

notice-needs-kitty = ketai には kitty グラフィックスプロトコル対応の端末が必要です (kitty、Ghostty、WezTerm、Konsole、またはそれらの中の herdr)。
    カバー画像なしで使うには: KETAI_NO_IMAGES=1 ketai
notice-mode-not-saved = config.toml にモードを保存できませんでした: { $error }
notice-invalid-name = 無効な名前です: 空、. で始まる名前、/ を含む名前は使えません
notice-playlist-exists = 「{ $name }」はすでにあります
notice-playlist-created = プレイリスト「{ $name }」を作成しました
notice-cannot-remove-current = 再生中の曲です: 変えるには次の曲へ進んでください
notice-removed-from = 「{ $name }」から削除しました
notice-remove-failed = 削除できませんでした: { $error }
notice-added-to = 「{ $name }」に追加しました
notice-add-failed = 追加できませんでした: { $error }

## 音声出力

app-output-default = デフォルト
app-output-none = デバイスなし
app-output-system-default = システムのデフォルト

## config.toml errors and warnings
config-syntax = { $detail }
config-not-a-section = { $section }: [{ $section }] セクションである必要があります
config-not-bool = { $key }: true または false である必要があります
config-not-color-text = { $key }: "#rrggbb" のような文字列である必要があります
config-bad-color-or-cover = { $key }: 無効な色 "{ $value }"（"#rrggbb" または "cover" を使用）
config-bad-color = { $key }: 無効な色 "{ $value }"（"#rrggbb" を使用）
config-unknown-key = { $key }: 不明なキーのため無視します
config-unknown-action = { $key }: 不明なアクションのため無視します
config-key-list-not-text = { $key }: リストは文字列である必要があります
config-not-key = { $key }: "ctrl+p" のようなキーまたはリストである必要があります
config-bad-key = { $key }: 無効なキー "{ $value }"
config-lyrics-mode = { $key }: "classic" または "karaoke" である必要があります
config-lyrics-size = { $key }: { $min }〜{ $max } の数値である必要があります（行）
config-not-lines = { $key }: 数値である必要があります（行数）
config-not-font = { $key }: フォントファイルのパスである必要があります
config-bad-language = { $key }: 無効な言語 { $value }（{ $valid } を使用）
config-unknown-section = { $section }: 不明なセクションのため無視します
config-key-conflict = keys: { $key } は { $first } と { $second } で重複しています
config-read-failed = 読み込めませんでした: { $error }
config-no-folder = フォルダのないパスです
config-mkdir-failed = フォルダを作成できませんでした: { $error }
config-write-failed = 書き込めませんでした: { $error }
config-save-failed = 保存できませんでした: { $error }

action-add-lyrics = 歌詞を追加（貼り付け）
action-in-player = 歌詞と再生中: { $action }
keys-group-player = 歌詞と再生中
notice-lyrics-saved = 歌詞を保存しました
notice-lyrics-not-saved = 歌詞を保存できませんでした: { $error }
