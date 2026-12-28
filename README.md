# Tabalong NetTools

Alat diagnostik jaringan untuk iOS, Android, Windows, dan macOS: Ping, Trace Route, DNS Lookup, Port Scan, Whois, IP Saya & Lokasi IP (IP publik perangkat dan perkiraan lokasi sebuah IP atau domain), Telnet, SSH/SFTP (dengan mode layar penuh), LAN Scan, Kalkulator Subnet (rentang IP, netmask, dan pembagian subnet, tanpa koneksi), HTTP Benchmark, Speed Test (ke server LibreSpeed, web, atau iperf3 milik sendiri), Wi-Fi Analyzer (melihat jaringan Wi-Fi yang saluran atau lebar kanalnya tumpang tindih, plus saran saluran; macOS, Windows, Android), My Server List, Recent Tasks, dan asisten AI opsional dengan kunci API milik pengguna sendiri (BYOK: OpenAI, Anthropic, Gemini, Grok, atau server kompatibel OpenAI seperti Ollama, 9Router, dan OmniRoute) yang bisa menjalankan perintah langsung di terminal SSH (terlihat, perintah hanya-baca otomatis, lainnya dengan persetujuan), serta menjadi asisten DevOps di layar Asisten AI: mengelola Daftar Server lewat prompt dan menjalankan satu perintah di banyak server sekaligus per grup, tag, atau nama (mis. cek dan pasang update apt di semua server grup Proxmox) memakai kredensial SSH tersimpan. Lihat [PRD.md](PRD.md) untuk lingkup produk dan [docs/ipc.md](docs/ipc.md) untuk kontrak UI dan backend. Rilis: [desktop](docs/release.md), [Android dan iOS](docs/release-mobile.md), [bahan halaman toko](docs/store-listing.md).

## Pasang

macOS lewat Homebrew:

```sh
brew install --cask manusiakemos/tap/tabalong-nettools
```

Installer desktop lain ada di [Releases](https://github.com/manusiakemos/tabalong-nettools/releases).

## Struktur

| Path | Isi |
|---|---|
| `crates/netkit` | Semua logika jaringan dalam Rust, tanpa ketergantungan pada Tauri. Setiap alat adalah `async fn` yang menerima parameter dan `Ctx` (pembatalan dan event sink). |
| `src-tauri` | Shell Tauri 2: perintah `task_start`/`task_cancel`/`task_input`, SQLite (riwayat, server, pengaturan), proyek iOS/Android di `gen/`. |
| `app` | UI Vue 3 + Vite + TypeScript, Tailwind, komponen gaya shadcn-vue, Pinia, vue-i18n (id/en), xterm.js. |

## Menjalankan

Kebutuhan: Rust stable, Bun, dan prasyarat Tauri 2 untuk platform tujuan (Xcode untuk iOS/macOS, Android SDK + NDK untuk Android).

```sh
bun install              # CLI Tauri di root
(cd app && bun install)  # dependensi UI

bun run tauri dev                  # desktop
bun run tauri ios dev              # simulator atau perangkat iOS
bun run tauri android dev          # emulator atau perangkat Android
bun run tauri build                # installer desktop
```

Untuk Android, set `NDK_HOME` ke folder NDK yang terpasang.

Build `dev` di perangkat mengambil tampilan dari dev server di komputer; kalau server itu mati, aplikasi menampilkan "Failed to request http://localhost:1420". Untuk APK yang berdiri sendiri:

```sh
bun run tauri android build --debug --apk --target aarch64
adb install -r src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

## Pemeriksaan

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd app && bun run build)          # vue-tsc + vite build
(cd app && bun test)               # test unit UI
```

CI (`.github/workflows/ci.yml`) menjalankan semuanya di Linux, plus clippy dan test `netkit` di Windows.

## Pihak ketiga

- Gambar bendera di Windows memakai font Twemoji Country Flags dari paket [`country-flag-emoji-polyfill`](https://github.com/talkjs/country-flag-emoji-polyfill) (kode: MIT, TalkJS). Grafis bendera dari [Twemoji](https://github.com/twitter/twemoji), © Twitter, Inc. dan kontributor lain, berlisensi [CC-BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- Bendera negara dan IP Saya & Lokasi IP memakai [country.is](https://country.is). This product includes GeoLite2 Data created by MaxMind, available from https://www.maxmind.com.

## Catatan platform

- **Ping dan Trace Route** memakai socket ICMP datagram tanpa root (macOS, iOS, Linux, Android) atau `IcmpSendEcho` (Windows, IPv4). Bila ICMP tidak tersedia, Ping otomatis beralih ke TCP ping.
- **LAN Scan** memakai ping sweep, probe TCP, dan mDNS. Setelah pemindaian selesai, tab **Kosong** menampilkan IP yang tidak menjawab (misalnya untuk memilih IP VM baru). Host yang sedang mati atau memblokir ping dan semua port yang diperiksa juga tampil sebagai kosong. Bila perangkat di jalur (proxy atau firewall ISP) menjawab port TCP atas nama semua alamat, misalnya saat memindai subnet publik dari luar jaringannya, jawaban itu diabaikan dan log menyebut port mana yang dipalsukan. Pindai dari dalam jaringan itu (misalnya lewat VPN) agar hasilnya akurat. MAC hanya tersedia di desktop (tabel ARP). Di iOS, mDNS lewat socket multicast butuh entitlement `com.apple.developer.networking.multicast` dari Apple. Tanpa entitlement itu, LAN Scan tetap berjalan, tapi tanpa mDNS.
- **Wi-Fi Analyzer** memakai CoreWLAN (macOS), Native Wifi/wlanapi (Windows), dan `WifiManager` lewat plugin Kotlin (Android); tidak ada di iOS karena tidak ada API publik untuk memindai Wi-Fi. Daftar Wi-Fi dianggap data lokasi oleh ketiga sistem: macOS 14+ menyembunyikan nama jaringan dan BSSID sampai aplikasi diberi izin Lokasi (diminta saat scan pertama; hanya bekerja di `.app` hasil bundle, bukan `tauri dev`); Windows 11 24H2+ menolak scan sampai Location services dan "Let desktop apps access your location" aktif; Android butuh izin lokasi presisi dan Lokasi aktif, dan hanya mengizinkan 4 scan per 2 menit, jadi mode pantau paling cepat tiap 30 detik. Lokasi tidak dibaca, disimpan, atau dikirim; izin itu hanya membuka daftar Wi-Fi. Lebar dan pusat kanal dibaca dari information element beacon (HT/VHT/HE/EHT) bila sistem tidak melaporkannya langsung.
- **Android 17+** memblokir akses ke alamat lokal sampai pengguna memberi izin `ACCESS_LOCAL_NETWORK` (di sistem tampil sebagai "Perangkat di sekitar"). Aplikasi memintanya saat dibuka; bila ditolak, alat menampilkan keterangan.
- **Emulator Android** merusak balasan ICMP dari internet dan tidak meneruskan TTL exceeded. Uji Ping ke `10.0.2.2`; Trace Route hanya bisa diuji di perangkat asli.
- **Speed Test** tidak punya server bawaan: tambahkan server sendiri, misalnya LibreSpeed (`docker run -d -p 8080:8080 ghcr.io/librespeed/speedtest`, lalu base URL `http://<server>:8080/`) atau `iperf3 -s` (port 5201). Untuk LibreSpeed di balik nginx, naikkan `client_max_body_size` agar upload memakai body besar. Server iperf3 hanya melayani satu uji sekaligus.
- **Bendera negara IP** memanggil `https://api.country.is` dari UI, hanya untuk IP publik, dan bisa dimatikan di Pengaturan.
- **IP Saya & Lokasi IP** memanggil layanan yang sama dari Rust, hanya saat tombol ditekan. Lokasi berupa perkiraan: sebagian IP (misalnya jaringan seluler) hanya diketahui negaranya, dan sebagian IP infrastruktur (misalnya `1.1.1.1`) tidak punya data sama sekali.
- **Penyimpanan**: SQLite biasa di direktori data aplikasi (tanpa enkripsi tingkat aplikasi di v1).
