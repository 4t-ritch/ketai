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
library-create-hint = c で作成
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

service-binary-at = バイナリ: { $path }
service-binary-missing = ketaid のバイナリが見つかりません
service-connected = ketaid に接続しました
service-starting = ketaid を起動中…
service-starting-sub = ユニットは有効です。応答を待っています
service-retrying-hints = 自動で再試行中 · q 終了
service-not-running = ketaid サービスが実行されていません
service-stopped-sub = ketaid.socket ユニットはインストール済みですが停止しています
service-enabled = 有効
service-start = サービスを開始
service-start-always = ログイン時に常に起動
service-stopped-hints = ⏎ 開始 · e 有効化 · r 再試行 · q 終了
service-not-installed = ketaid サービスがインストールされていません
service-no-units = ketaid の systemd ユニットがありません
service-install = インストールして開始
service-install-hints = ⏎ インストールして開始 · r 再試行 · q 終了
service-unresponsive = ketaid が応答しません
service-unresponsive-sub = プロセス { $pid } が制御ソケットに応答しません
service-restart = 再起動
service-restart-hints = ⏎ 再起動 · r 再試行 · q 終了
service-no-systemd-sub = ユーザーの systemd がありません。手動モードで起動します
service-start-hints = ⏎ 開始 · r 再試行 · q 終了
service-working = 処理中…
service-restart-confirm = プロセス { $pid } を再起動しますか？  y 確定 · esc キャンセル
header-disconnected = ketaid 未接続
