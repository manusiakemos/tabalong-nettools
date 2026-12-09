# Rilis desktop dan pembaruan otomatis

Aplikasi desktop (macOS dan Windows) memeriksa versi baru di
`https://github.com/manusiakemos/tabalong-nettools-releases/releases/latest/download/latest.json`.
Repo kode ini privat, jadi installer dan `latest.json` diterbitkan ke repo rilis
publik terpisah yang hanya berisi Releases. Aplikasi mobile diperbarui lewat App Store
dan Play Store, bukan lewat updater ini.

Alurnya: tag `v<versi>` di repo ini menjalankan `.github/workflows/release.yml`.
Workflow membuat draft release di repo rilis, membangun dan menandatangani installer
macOS (Apple silicon, Intel) dan Windows, mengunggahnya bersama `latest.json`,
memeriksa ketiga platform ada di `latest.json`, lalu menerbitkan release sebagai
`latest`. Build berjalan berurutan (`max-parallel: 1`) karena tiap job menggabungkan
platformnya ke `latest.json` yang sama. Tag yang release-nya sudah terbit ditolak, jadi
rilis yang sedang diunduh pengguna tidak pernah tertimpa. Selama masih draft, aplikasi yang terpasang belum melihatnya.

## Penyiapan sekali

1. **Repo rilis publik.** Buat `manusiakemos/tabalong-nettools-releases` (public) dengan
   satu commit awal (misalnya README), karena tag release butuh commit di repo itu.
2. **Token.** Buat fine-grained personal access token dengan akses hanya ke repo rilis,
   izin *Contents: Read and write*. Simpan sebagai secret `RELEASES_TOKEN` di repo ini.
3. **Kunci tanda tangan updater.** Kuncinya sudah dibuat di
   `~/.tauri/tabalong-nettools.key` (password di `~/.tauri/tabalong-nettools.key.password`),
   dan kunci publiknya ada di `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).
   - Simpan isi berkas kunci sebagai secret `TAURI_SIGNING_PRIVATE_KEY` dan password-nya
     sebagai `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
   - Cadangkan kedua berkas di password manager. Kunci yang hilang berarti aplikasi yang
     sudah terpasang tidak bisa diperbarui lagi; pengguna harus memasang ulang manual.
   - Bila kunci diganti, perbarui `pubkey` dan rilis versi baru sebelum kunci lama dibuang.
4. **Penandatanganan kode (disarankan).** Tanpa ini installer tetap dibangun, tetapi macOS
   Gatekeeper dan Windows SmartScreen akan memperingatkan pengguna.
   - macOS: `APPLE_CERTIFICATE` (sertifikat Developer ID Application `.p12` dalam base64),
     `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, dan untuk notarisasi
     `APPLE_ID`, `APPLE_PASSWORD` (app-specific password), `APPLE_TEAM_ID`.
   - Windows: `WINDOWS_CERTIFICATE` (`.pfx` dalam base64) dan `WINDOWS_CERTIFICATE_PASSWORD`.

Menyimpan secret dari terminal (contoh):

```sh
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/tabalong-nettools.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD < ~/.tauri/tabalong-nettools.key.password
gh secret set RELEASES_TOKEN   # tempel token saat diminta
```

## Merilis versi baru

1. Naikkan `version` di `src-tauri/tauri.conf.json` (dan `workspace.package.version` di
   `Cargo.toml`, serta `version` di `package.json` agar seragam).
2. Merge ke `main`, lalu buat tag yang sama persis: `git tag v0.2.0 && git push origin v0.2.0`.
   Workflow menolak tag yang tidak cocok dengan versi di `tauri.conf.json`.
3. Pantau workflow *Release (desktop)*. Setelah job *Publish release* hijau, aplikasi
   desktop yang terpasang menawarkan pembaruan saat dibuka berikutnya (paling banyak sekali
   sehari), atau langsung lewat Pengaturan > Tentang > Periksa pembaruan.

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
