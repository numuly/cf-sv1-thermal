# CF-SV1 Thermal

<p align="center"><a href="README.md">简体中文</a> | <a href="README.en.md">English</a> | <a href="README.ja.md">日本語</a></p>

Panasonic CF-SV1 向けの **Linux サーマル／パフォーマンス管理ツール**：SV1 のファン／消費電力関連の EC パラメータをすべてリバースエンジニアリングし、out-of-tree の `panasonic_ec` hwmon カーネルモジュールを通じて Linux 上でファンと電力設定を完全に制御します。

温度とシステム負荷に応じた自動調整に加え、ファン、CPU パフォーマンス、電力制限を手動で調整でき、静音／低温／高性能／省電力を柔軟に切り替えられます。

現在の 2.x メインラインは out-of-tree `panasonic_ec` hwmon カーネルモジュール + 単一の std-only Rust `sv` バイナリ（daemon + CLI）+ systemd/udev 統合で構成されています。`acpi_call`、`sv-hw`、sentinel/timer、`sv-acpi-guard`、`sv-tray` は不要で、ユーザー空間は sysfs 経由でのみモジュールを制御します。旧版のソースとドキュメントは `CF-SV1 Thermal old/` にアーカイブとして残しており、現在のビルドやリリースには含まれません。

## 対応プラットフォーム

- **`CFSV1*` のみ対応**：EC レジスタ、コマンドバイト、温度テーブル、sysfs ABI はすべて CF-SV1 の定数です。設定で選べるのはポリシーとファンプロファイル名のみで、機種の追加はできません。`docs/contract.md` / `docs/abi.md` を参照してください。
- 読み取り／観測コマンドは、実際に見える sysfs の範囲で非対応機でも動作します。制御の引き継ぎには `panasonic_ec` モジュールと対応ハードウェア ABI が必要です。

## インストール

```sh
sudo apt install ./sv_*.deb
sudo dnf install ./sv-*.rpm
sudo pacman -U sv-*.pkg.tar.zst
```

`systemd` と `dkms` に依存します（カーネルヘッダー、`mokutil` は推奨）。`acpi_call` のインストールは不要です。対応ハードウェアでは初回インストール時に `sv.service` を有効化し、再起動を促します。再起動後は `modules-load.d` がモジュールを読み込み、`sv.service` が起動します。依存関係、オフラインプリフライト、Secure Boot/MOK の詳細は `packaging/README.md` を参照してください。sv のアップグレード時は必要に応じて `panasonic_ec` を再ビルドし、安全な条件下で一時的にファームウェアへ制御を戻します。

## よく使うコマンド

詳細は `sv --help` / `sv help <command>` を正とし、オプションは実際の出力に従います。

```sh
sv status                  # 設定／テレメトリ／デーモン状態の概要
sv sensors                 # 温度／消費電力／ファン／PL／エラーなどの読み取り専用センサー
sv policy --kv             # 現在有効なポリシー／意図／目標レバー（--json/--kv 対応）
sv doctor [--all|--json]   # 読み取り専用ヘルスチェック。異常時は exit 1
sv tier [auto|power-saver|balanced|performance]  # auto：AC 時は全コア 10 秒ビジーで performance に移行、全コアビジーでなくなって 60 秒で balanced に復帰。バッテリー駆動時（または電源状態不明時）は power-saver を強制
sv turbo [auto|on|off]     # ターボポリシー。温度／障害／バッテリーガードの制約あり
sv firmware [on|off]       # on でファン／PL／EPP をファームウェアへ返却、off で sv のクローズドループ制御に戻す
sv pl [auto|N [M]|--reset|--clear]  # PL（各 3..=20 W）を設定、または自動に戻す
sv fan-profile [quiet|cool|list]  # ファンプロファイルの表示／切り替え
sv restore                 # 設定と意図を既定値（ファームウェア返却）にリセット。サービス停止や autostart 変更はしない
sv off / sv on             # sv.service の停止／起動（off は turbo を変更せず、autostart も変更しない）
sv menu                    # 対話メニュー（TTY ではリッチ UI、パイプ／TERM=dumb ではリニアモード）
```

`sv mode` / `sv intent` は**互換エイリアス**にすぎず、主な入口ではありません。`--dry-run` はすべてのコマンドを書き込みなしで計画します。安全性に関わる書き込み（`firmware`/`restore`/`off`/`on`/`autostart` など）には root 権限が必要です。

## 機械可読出力と終了コード

- 成功時 `--json` は `{"schema_version":1,"ok":true,"command":"…","data":{…}}` を出力します。失敗時は stdout にちょうど 1 つの `{"schema_version":1,"ok":false,"command":"…","error":{"code":"…","message":"…"}}` を出力します。
- `--kv` はフラットな `key=value` 行を出力します。`--json` と `--kv` の併用は使用法エラー（exit 2）です。
- 終了コード：`0` 成功、`1` `sv doctor` 異常、`2` 使用法／設定エラー、`3` IO／サービス失敗またはセンサー欠落・縮退。

## 安全性 / fail-safe

ベースラインは cool で、どのコンポーネントがクラッシュしてもマシンは cool より高温になりません。`panasonic_ec` カーネルモジュールが唯一の EC/ACPI 実行者で、ホワイトリスト方式のメソッドと値域のみ受け付けます。`sv` デーモンは非特権 `sv:sv`（systemd によるハードニング、CAP なし）で動作し、hwmon sysfs 経由でのみ制御し、EC/ACPI に直接アクセスしません。`acpi_call`、`sv-hw`、独立したセンチネル／タイマー、`sv-acpi-guard` は不要です。

カーネル側の保護は独立しています：ハートビートタイムアウト watchdog と臨界温度 thermal trip（どの ownership でも cool／ファームウェアへの返却を強制）。サスペンド／レジューム／再起動／ACPI 失敗時はファームウェアハンドバックを維持または復帰し、自動的に制御を奪い返しません。ユーザー空間の設定解析は厳格で fail-closed：起動／リロード時に設定不正、エラーカウンタ非ゼロ、温度が安全でない、またはセンサー欠落の場合は制御をファームウェアに保持／返却し、明示的な `sv firmware off`（または原因修正後の `systemctl reload sv`）がない限り制御を再取得しません。制御意図 `/etc/sv/mode` は root 専用（`0644 root:root`）。`sv-ctl` グループは既存権限の範囲で `/var/lib/sv/{tier,turbo}` と手動ファンマーカーにのみ書き込めます。

## デプロイ / ロールバック

新規インストール、アップグレード、ロールバックはいずれも配布パッケージで行います。アップグレードは `/etc/sv/config.toml`、意図、`/etc/default/sv` を保持し、必要に応じて DKMS モジュールを再ビルドし、安全な条件下でサービスを再起動します。

ロールバックは前バージョンのパッケージを再インストールし、`sv doctor` で確認します。インストール／アップグレード／アンインストールスクリプト、DKMS 自動再ビルド、MOK、ロールバックの詳細は `packaging/README.md` を参照してください。

## テスト

```sh
cd userspace
cargo test --offline --locked
cargo clippy --offline --locked --all-targets -- -D warnings
cd ..
bash scripts/check-versions.sh
bash scripts/m4-offline-check.sh   # m3 のカーネルビルド／セルフテスト、ユーザー空間テスト、パッケージのオフライン検査を含む
```

`scripts/m4-offline-check.sh` の最終行は `M4 OFFLINE CHECK: OK` である必要があります。オフラインゲートはモジュールのロード、EC への書き込み、システム変更を行いません。実機／デプロイ／熱動作のエビデンスは契約に従い `ec/evidence/` に記録されます。本 README は未検証項目が合格したとは主張しません。

## ドキュメント

- パッケージ／アップグレード／ロールバック：[packaging/README.md](packaging/README.md)
- 設計ベースライン：[design.md](design.md)
- 契約／ABI：[docs/contract.md](docs/contract.md)、[docs/abi.md](docs/abi.md)
- daemon/CLI：[docs/daemon.md](docs/daemon.md)、[docs/cli.md](docs/cli.md)
- ゲート／テストレポート：[docs/gates.md](docs/gates.md)、[docs/test-report.md](docs/test-report.md)
- リファクタリング計画と決定記録：[docs/refactor-plan.md](docs/refactor-plan.md)、`docs/decisions/`
- 開発／運用ルール：[AGENTS.md](AGENTS.md)

ライセンス：MIT、[LICENSE](LICENSE) を参照；リポジトリ `numuly/cf-sv1-thermal`。
