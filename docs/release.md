# Rilis desktop dan pembaruan otomatis

Aplikasi desktop (macOS dan Windows) memeriksa versi baru di
`https://github.com/manusiakemos/tabalong-nettools/releases/latest/download/latest.json`,
yaitu GitHub Releases repo publik ini. Aplikasi mobile diperbarui lewat App Store
dan Play Store, bukan lewat updater ini.

Alurnya: tag `v<versi>` di repo ini menjalankan `.github/workflows/release.yml`.
Workflow membuat draft release, membangun dan menandatangani installer
macOS (Apple silicon, Intel) dan Windows, mengunggahnya bersama `latest.json`,
memeriksa ketiga platform ada di `latest.json`, lalu menerbitkan release sebagai
`latest`. Build berjalan berurutan (`max-parallel: 1`) karena tiap job menggabungkan
platformnya ke `latest.json` yang sama. Tag yang release-nya sudah terbit ditolak, jadi
rilis yang sedang diunduh pengguna tidak pernah tertimpa. Selama masih draft, aplikasi yang terpasang belum melihatnya.

## Penyiapan sekali

Release dibuat dengan token bawaan workflow (`permissions: contents: write`), jadi tidak
perlu token pribadi.

1. **Kunci tanda tangan updater.** Kuncinya sudah dibuat di
   `~/.tauri/tabalong-nettools.key` (password di `~/.tauri/tabalong-nettools.key.password`),
   dan kunci publiknya ada di `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).
   - Simpan isi berkas kunci sebagai secret `TAURI_SIGNING_PRIVATE_KEY` dan password-nya
     sebagai `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
   - Cadangkan kedua berkas di password manager. Kunci yang hilang berarti aplikasi yang
     sudah terpasang tidak bisa diperbarui lagi; pengguna harus memasang ulang manual.
   - Bila kunci diganti, perbarui `pubkey` dan rilis versi baru sebelum kunci lama dibuang.
2. **Penandatanganan dan notarisasi macOS (wajib).** Build macOS berhenti dengan error bila salah satu
   secret Apple belum ada, karena Gatekeeper menolak aplikasi tanpa tanda tangan yang diunduh dari
   internet.
   1. Daftar Apple Developer Program atas nama penerbit, lalu catat Team ID (*Membership details*).
   2. Di *Certificates, Identifiers & Profiles* > *Certificates*, buat **Developer ID Application**
      (bukan *Apple Development* atau *Apple Distribution*). Unduh dan buka berkasnya agar masuk Keychain.
   3. Di Keychain Access, ekspor sertifikat beserta kuncinya sebagai `.p12` dengan password.
   4. Buat app-specific password di https://account.apple.com (*Sign-In and Security*) untuk notarisasi.
   5. Simpan secret:

      ```sh
      base64 -i developer-id.p12 | gh secret set APPLE_CERTIFICATE
      gh secret set APPLE_CERTIFICATE_PASSWORD          # password .p12
      gh secret set APPLE_SIGNING_IDENTITY --body "Developer ID Application: <Nama> (<TEAM_ID>)"
      gh secret set APPLE_ID --body <email Apple ID>
      gh secret set APPLE_PASSWORD                      # app-specific password
      gh secret set APPLE_TEAM_ID --body <TEAM_ID>
      ```

      Nama identitas yang tepat terlihat dengan `security find-identity -v -p codesigning`.
3. **Penandatanganan Windows (disarankan).** Tanpa ini installer tetap dibangun, tetapi Windows
   SmartScreen akan memperingatkan pengguna. Secret: `WINDOWS_CERTIFICATE` (`.pfx` dalam base64) dan
   `WINDOWS_CERTIFICATE_PASSWORD`.

Menyimpan secret dari terminal (contoh):

```sh
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/tabalong-nettools.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD < ~/.tauri/tabalong-nettools.key.password
```

## Merilis versi baru

1. Naikkan `version` di `src-tauri/tauri.conf.json` (dan `workspace.package.version` di
   `Cargo.toml`, serta `version` di `package.json` agar seragam).
2. Merge ke `main`, lalu buat tag yang sama persis: `git tag v0.2.0 && git push origin v0.2.0`.
   Workflow menolak tag yang tidak cocok dengan versi di `tauri.conf.json`.
3. Pantau workflow *Release (desktop)*. Setelah job *Publish release* hijau, aplikasi
   desktop yang terpasang menawarkan pembaruan saat dibuka berikutnya (paling banyak sekali
   sehari), atau langsung lewat Pengaturan > Tentang > Periksa pembaruan.

### Rilis satu platform saja

Tag selalu membangun semua platform. Untuk menerbitkan sebagian (misalnya rilis pertama hanya macOS),
jalankan workflow manual dari `main`: tab Actions > *Release (desktop)* > *Run workflow* > pilih
`macos` (atau `windows`). Workflow membuat tag `v<versi>` dari `tauri.conf.json` saat release terbit,
dan hanya memeriksa platform yang dibangun di `latest.json`. Platform lain bisa menyusul di versi
berikutnya; aplikasi di platform yang belum ada di `latest.json` tidak menerima pembaruan dari rilis itu.

### macOS tanpa notarisasi (sementara)

Selama sertifikat Developer ID belum ada, rilis macOS bisa dibuat dengan mencentang
`macos_unsigned` saat *Run workflow*. Aplikasinya ditandatangani *ad-hoc*, sehingga macOS menolak
membukanya pertama kali tetapi menawarkan **Open Anyway** di *System Settings > Privacy & Security*
(tanpa tanda tangan sama sekali, macOS melaporkan aplikasi "rusak" tanpa pilihan itu). Pembaruan
otomatis tetap aman karena paketnya diverifikasi dengan kunci updater. Tag biasa tidak pernah
membangun macOS tanpa tanda tangan.

## Homebrew

Aplikasi macOS juga tersedia lewat tap sendiri:

```sh
brew install --cask manusiakemos/tap/tabalong-nettools
```

Cask-nya ada di repo `manusiakemos/homebrew-tap` (`Casks/tabalong-nettools.rb`) dan dibuat dari
`packaging/homebrew/tabalong-nettools.rb.in` oleh `packaging/homebrew/render-cask.sh`, yang mengunduh
kedua DMG rilis untuk menghitung `sha256`. Selama build belum dinotarisasi, cask menampilkan petunjuk
*Open Anyway* setelah instalasi. Cask memakai `auto_updates true`, karena aplikasi memperbarui dirinya
sendiri; `brew upgrade` tidak perlu.

Job *Publish release* memperbarui cask otomatis setelah rilis yang berisi macOS, bila secret
`HOMEBREW_TAP_PAT` ada: fine-grained token yang hanya boleh mengakses repo `homebrew-tap`, dengan izin
**Contents: Read and write**.

```sh
gh secret set HOMEBREW_TAP_PAT -R manusiakemos/tabalong-nettools
```

Tanpa secret itu, perbarui manual:

```sh
packaging/homebrew/render-cask.sh manusiakemos/tabalong-nettools <release-id> v<versi> <true|false> \
  > ../homebrew-tap/Casks/tabalong-nettools.rb
```

Repo resmi `homebrew/cask` hanya menerima aplikasi yang lolos Gatekeeper (ditandatangani dan
dinotarisasi), jadi pengajuan ke sana menunggu sertifikat Developer ID.

## Situs web

Situs web (repo `manusiakemos/tabalong-nettools-web`) membaca rilis `latest` saat dibangun, jadi
halaman unduhannya mengikuti rilis baru setelah situs dibangun ulang. Job *Publish release* memicu
build ulang itu lewat `repository_dispatch` bernama `nettools-release`.

Pemicu itu memakai token sendiri, bukan token workflow ini, karena `GITHUB_TOKEN` hanya berlaku di
repo ini:

1. Buat fine-grained personal access token yang hanya boleh mengakses repo `tabalong-nettools-web`,
   dengan izin **Contents: Read and write**.
2. Simpan sebagai secret `WEB_DEPLOY_PAT` di repo ini:

   ```sh
   gh secret set WEB_DEPLOY_PAT -R manusiakemos/tabalong-nettools
   ```

Selama secret itu belum ada, langkahnya dilewati dengan catatan dan rilis tetap terbit. Situs juga
bisa dibangun ulang manual dari repo situs (workflow *Deploy*).

## Build lokal

`createUpdaterArtifacts` aktif, jadi `bun tauri build` di mesin lokal butuh kunci privat:

```sh
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/tabalong-nettools.key)"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$(cat ~/.tauri/tabalong-nettools.key.password)"
bun tauri build
```

Untuk build cepat tanpa artefak updater:
`bun tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'`.
`bun tauri dev` tidak terpengaruh.
