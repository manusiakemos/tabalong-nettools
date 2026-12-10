# Rilis Android dan iOS

Tag `v<versi>` menjalankan dua workflow: *Release (desktop)* (lihat [release.md](release.md)) dan
*Release (mobile)* (`.github/workflows/release-mobile.yml`). Workflow mobile membangun:

| Platform | Hasil | Tujuan |
|---|---|---|
| Android | `tabalong-nettools-<versi>.aab` dan `.apk`, ditandatangani dengan upload key | AAB ke Google Play (jalur *Internal testing*, status draft); APK untuk dipasang langsung saat beta |
| iOS | `tabalong-nettools-<versi>.ipa`, ditandatangani untuk App Store | TestFlight |

Kedua paket juga disimpan sebagai artifact workflow selama 90 hari. Langkah yang secret-nya belum
ada dilewati dengan catatan, jadi workflow aman dijalankan sebelum akun toko siap. Jalankan manual
dari tab Actions (*Release (mobile)* > *Run workflow*) untuk membangun tanpa tag; centang *Upload*
bila hasilnya juga mau dikirim ke toko.

Setiap PR juga membangun APK rilis tanpa tanda tangan dan build simulator iOS di CI, supaya kerusakan
build mobile ketahuan sebelum merge.

## Nomor versi

- Versi diambil dari `version` di `src-tauri/tauri.conf.json`; tag harus sama persis.
- Android: `versionCode` dihitung Tauri dari versi (`0.1.0` menjadi `1000`, `0.2.0` menjadi `2000`).
  Google Play menolak `versionCode` yang sudah pernah diunggah, jadi setiap unggahan butuh versi baru.
- iOS: `CFBundleVersion` diisi nomor run workflow, jadi selalu naik walau versi sama.

## Android: penyiapan sekali

1. **Daftar akun Google Play Console** (personal, sesuai PRD). Akun personal baru wajib uji tertutup
   dengan minimal 12 penguji selama 14 hari berturut-turut sebelum boleh rilis produksi.
2. **Buat upload key** di komputer sendiri, simpan di luar repo, dan cadangkan ke password manager:

   ```sh
   keytool -genkey -v -keystore ~/.android-keys/tabalong-nettools-upload.jks \
     -keyalg RSA -keysize 2048 -validity 10000 -alias upload
   ```

   Pakai *Play App Signing* (bawaan untuk aplikasi baru): Google memegang kunci penandatanganan
   aplikasi, kita hanya memegang upload key. Upload key yang hilang bisa di-reset lewat Play Console.
3. **Simpan secret** di repo ini:

   ```sh
   base64 -i ~/.android-keys/tabalong-nettools-upload.jks | gh secret set ANDROID_KEY_BASE64
   gh secret set ANDROID_KEY_ALIAS --body upload
   gh secret set ANDROID_KEY_PASSWORD   # tempel password keystore
   ```

   Workflow memakai satu password untuk keystore dan kunci, sama seperti panduan Tauri; buat keduanya
   sama saat menjalankan `keytool`, dan jangan awali password dengan spasi.
4. **Unggahan pertama dilakukan manual.** Google Play API tidak bisa mengunggah ke aplikasi yang belum
   punya build. Jalankan workflow dengan tag atau manual, unduh AAB dari artifact, lalu di Play Console:
   *Create app* > paket `id.go.tabalongkab.nettools` > *Testing* > *Internal testing* > unggah AAB.
5. **Unggahan otomatis (opsional, setelah langkah 4).** Bila secret di bawah diisi sebelum ada build
   pertama di Play Console, langkah unggah di setiap rilis akan gagal (paketnya tetap tersimpan sebagai
   artifact).

   Buat service account di Google Cloud, aktifkan *Google Play Android
   Developer API*, undang service account itu di Play Console (*Users and permissions*) dengan izin
   merilis ke jalur testing, lalu:

   ```sh
   gh secret set PLAY_SERVICE_ACCOUNT_JSON < service-account.json
   ```

   Sejak itu setiap tag mengunggah AAB ke *Internal testing* sebagai **draft**. Rilis ke penguji atau ke
   produksi tetap dilakukan manual di Play Console.

### Build lokal yang ditandatangani

```sh
cat > src-tauri/gen/android/keystore.properties <<EOF
keyAlias=upload
password=<password>
storeFile=$HOME/.android-keys/tabalong-nettools-upload.jks
EOF
NDK_HOME=$ANDROID_HOME/ndk/<versi> bun tauri android build --aab --apk
```

`keystore.properties` sudah diabaikan git. Tanpa berkas itu build rilis tetap jadi, tetapi tidak
ditandatangani.

## iOS: penyiapan sekali

1. **Daftar Apple Developer Program** (personal, sesuai PRD) dan catat Team ID.
2. **Daftarkan App ID** `id.go.tabalongkab.nettools` di *Certificates, Identifiers & Profiles*, lalu buat
   aplikasinya di App Store Connect.
3. **Sertifikat dan provisioning profile** (penandatanganan manual, seperti panduan Tauri):
   - Buat sertifikat *Apple Distribution*, pasang di Keychain, ekspor sebagai `.p12` berpassword.
   - Buat provisioning profile *App Store Connect* untuk App ID tadi.
4. **API key App Store Connect** untuk TestFlight: *Users and Access* > *Integrations* > tambah key
   (akses Developer). Catat Issuer ID dan Key ID, unduh `.p8` (hanya bisa sekali).
5. **Simpan secret:**

   ```sh
   base64 -i distribution.p12 | gh secret set IOS_CERTIFICATE
   gh secret set IOS_CERTIFICATE_PASSWORD
   base64 -i TabalongNetTools_AppStore.mobileprovision | gh secret set IOS_MOBILE_PROVISION
   gh secret set APPLE_TEAM_ID --body <TEAM_ID>
   gh secret set APPLE_API_ISSUER --body <ISSUER_ID>
   gh secret set APPLE_API_KEY --body <KEY_ID>
   gh secret set APPLE_API_KEY_P8 < AuthKey_<KEY_ID>.p8
   ```

6. **Multicast (opsional).** mDNS di LAN Scan butuh entitlement `com.apple.developer.networking.multicast`,
   yang harus diminta ke Apple. Tanpa itu LAN Scan tetap berjalan, hanya tanpa nama layanan mDNS.

### Enkripsi (kepatuhan ekspor)

SSH dan SFTP memakai `russh` dengan kriptografi `ring` (AES, ECDH, ML-KEM) yang dibundel di
aplikasi, bukan hanya enkripsi bawaan iOS. Semuanya algoritme standar, tanpa algoritme buatan sendiri.

- Menurut tabel dokumen ekspor Apple, algoritme standar di luar sistem operasi hanya butuh dokumen
  di App Store Connect berupa deklarasi enkripsi Prancis (ANSSI), dan itu pun hanya bila aplikasi
  dijual di Prancis. Karena itu Prancis dikeluarkan dari daftar negara (*Pricing and
  Availability*).
- Tanpa Prancis tidak ada dokumen yang wajib diunggah, jadi `ITSAppUsesNonExemptEncryption` tetap
  `false` (Apple: `false` berarti enkripsi yang dikecualikan dari kewajiban dokumen, termasuk
  pustaka pihak ketiga). Nilai `true` tanpa `ITSEncryptionExportComplianceCode` ditolak saat unggah
  dengan galat 90592.
- Bila Prancis mau dibuka: unggah deklarasi ANSSI di App Store Connect, tunggu kode dari Apple,
  lalu set `true` dan tambahkan `ITSEncryptionExportComplianceCode` di `project.yml` dan
  `Info.plist`.
- Ekspor dari AS dengan enkripsi standar memakai pengecualian *mass market* (EAR 740.17(b)(1)),
  yang mewajibkan laporan *self-classification* tahunan ke BIS paling lambat 1 Februari.

## Penyiapan yang sudah dilakukan

Tim Apple `Q5Q5KKYWU7` (akun Mahryan Rakhmatullah). App ID, sertifikat *Apple Distribution*
(berlaku sampai 2027-12-10), profile *Tabalong NetTools App Store*, record App Store Connect
(Apple ID 6845354638), dan API key CI *Tabalong NetTools CI* (role Developer) sudah dibuat, dan
ketujuh secret iOS sudah terpasang. Sertifikat dan profile harus diperbarui sebelum 2027-12-10.

Build IPA dijalankan tanpa variabel `APPLE_API_*`: tauri-cli meminta `APPLE_API_KEY_PATH` begitu
`APPLE_API_KEY` ada. Tanda tangan tetap manual; API key hanya dipakai untuk unggah ke TestFlight.

## Setelah unggah

- Isi halaman toko dan pertanyaan kepatuhan dari [store-listing.md](store-listing.md).
- Android: buat jalur *Closed testing*, undang 15 sampai 20 penguji, dan pastikan mereka tetap ikut
  14 hari berturut-turut sebelum mengajukan akses produksi.
- iOS: tambahkan penguji di TestFlight, lalu ajukan review App Store dari build yang sama.
