# PRD - Tabalong NetTools

Dec 4, 2026 · @hafiz nugraha · diperbarui Dec 8, 2026

## Ringkasan

Tabalong NetTools adalah aplikasi alat diagnostik jaringan lintas platform (iOS, Android, Windows, macOS) untuk publik, dikembangkan oleh Diskominfo Kabupaten Tabalong. Fungsinya setara iNetTools Pro untuk alat jaringan: Ping, Trace Route, DNS Lookup, Port Scan, Whois, IP Saya & Lokasi IP, Telnet, LAN Scan, My Server List, dan Recent Tasks. Aplikasi ini murni alat publik: tanpa akun, tanpa login, tanpa backend, dan tanpa pemantauan server.

Keputusan stack: Tauri 2 untuk shell dan build lintas platform, Rust untuk seluruh logika jaringan, dan Vue 3 + Vite (tanpa meta-framework) + shadcn-vue untuk UI. Satu basis kode menghasilkan empat target, dan crate Rust `netkit` bisa dipakai ulang di luar Tauri bila stack UI berubah.

| Item | Keputusan |
|---|---|
| Nama kerja | Tabalong NetTools |
| Platform v1 | iOS, Android, Windows, macOS |
| Stack | Tauri 2, Rust, Vue 3 + Vite, TypeScript, SQLite |
| Pemilik produk | Diskominfo Kabupaten Tabalong |
| Pengguna awal | Publik: admin jaringan, pengembang, teknisi, dan pengguna umum |
| Distribusi awal | Publik di App Store dan Play Store (akun pengembang personal), installer desktop dari situs unduhan; TestFlight dan uji tertutup untuk beta |
| Login | Tanpa login |
| Model | Gratis; semua fitur terbuka, tanpa versi Pro atau pembelian dalam aplikasi |

## Latar belakang dan tujuan

Alat diagnostik jaringan seperti iNetTools Pro adalah aplikasi pihak ketiga dan di luar kendali Diskominfo. Tabalong NetTools menyatukan alat-alat itu dalam satu aplikasi yang dikelola sendiri, tanpa mengirim riwayat pengecekan ke layanan luar; satu-satunya pengiriman keluar adalah alamat IP publik untuk bendera negara (bisa dimatikan) dan untuk IP Saya & Lokasi IP (hanya saat dijalankan pengguna). Ini sejalan dengan prinsip kedaulatan data (UU PDP dan SPBE).

### Tujuan v1

- Siapa pun bisa mendiagnosis masalah jaringan dari ponsel maupun laptop tanpa memasang banyak aplikasi.
- Daftar server milik pengguna dan riwayat pengecekan tersimpan lokal, dan setiap alat bisa dijalankan langsung dari entri server.
- Aplikasi berjalan di iOS, Android, Windows, dan macOS dari satu basis kode.

### Metrik keberhasilan

| Metrik | Target v1 |
|---|---|
| Platform yang lolos uji fitur inti | 4 dari 4 |
| Waktu dari buka aplikasi sampai ping pertama | di bawah 5 detik |
| Ketersediaan di toko aplikasi | App Store dan Play Store, plus installer desktop |
| Pengguna aktif tiap bulan | disepakati bersama Diskominfo (belum ditetapkan) |

## Pengguna dan use case

| Pengguna | Kebutuhan utama | Perangkat |
|---|---|---|
| Admin jaringan dan infrastruktur | Cek server dan layanan, uji port dan DNS | Mac, Windows, ponsel |
| Pengembang aplikasi dan layanan web | Uji konektivitas API, DNS, dan port dari lingkungan lokal | Mac, Windows |
| Teknisi lapangan dan pengguna umum | Cek koneksi, cari perangkat di LAN, uji ping ke server tujuan | Android, iOS |
| Pemilik situs dan layanan kecil | Cek apakah situs atau layanannya hidup dari ponsel | Ponsel |

### Skenario utama

1. Sebuah situs tidak bisa dibuka: operator menjalankan DNS Lookup, Ping, lalu Port Scan ke port 80 dan 443 untuk menentukan masalah ada di DNS, jaringan, atau layanan.
2. Teknisi menjalankan LAN Scan untuk mencari perangkat yang aktif di jaringan kantor atau rumah, lalu Ping ke server tujuan.
3. Admin membuka perangkat jaringan lewat Telnet untuk memeriksa konfigurasi, atau mengecek apakah sebuah layanan menjawab di port tertentu.

## Lingkup

Versi 1 mencakup modul-modul alat jaringan di bawah dan penyimpanan lokal.

| Kategori | Isi |
|---|---|
| Masuk v1 | Ping, Trace Route, DNS Lookup, Port Scan, Whois, IP Saya & Lokasi IP, Telnet, SSH dan SFTP, LAN Scan, Kalkulator Subnet, HTTP Benchmark (khusus desktop), Speed Test ke server milik pengguna (HTTP/LibreSpeed atau iperf3), Wi-Fi Analyzer (macOS, Windows, Android), My Server List, Recent Tasks; bendera negara IP; pembaruan otomatis desktop; ekspor hasil; tema terang dan gelap; bahasa Indonesia dan Inggris |
| Ditunda (v1.x) | SNMP, enkripsi database lokal (SQLCipher), port forwarding SSH |
| Di luar lingkup | Server Monitor dan notifikasi status server; login SSO, preset server Pemkab, dan sinkron daftar server; backend; server Speed Test bawaan; pemindaian jaringan milik pihak lain tanpa izin; serangan atau pengujian penetrasi otomatis; packet capture; VPN |

Ketentuan penggunaan: Port Scan dan LAN Scan hanya untuk jaringan dan server yang dimiliki pengguna atau diizinkan pemiliknya. Aplikasi menampilkan peringatan ini saat pertama kali dipakai.

## Kebutuhan fungsional

Setiap modul berjalan sebagai tugas (task) yang bisa dibatalkan, hasilnya tampil bertahap (streaming), dan otomatis masuk ke Recent Tasks. Pengecualiannya Kalkulator Subnet: hasilnya langsung dihitung di layar saat pengguna mengetik, jadi tidak menjadi tugas dan tidak masuk riwayat.

| Modul | Fungsi | Kriteria penerimaan |
|---|---|---|
| Ping | ICMP ke host atau IP, jumlah paket, interval, ukuran paket dan timeout bisa diatur; tampil min, rata-rata, maks, jitter, dan persentase paket hilang; fallback ke TCP ping bila ICMP tidak diizinkan | Hasil per paket muncul saat diterima; tombol berhenti menghentikan tugas dalam 1 detik |
| Trace Route | Jalur hop dengan TTL bertahap, nama host (reverse DNS) dan latensi tiap hop | Hop yang tidak menjawab ditandai, tidak menggantung; batas hop maksimum bisa diatur |
| DNS Lookup | Record A, AAAA, CNAME, MX, NS, TXT, SOA, PTR; pilih resolver (sistem, 1.1.1.1, 8.8.8.8, atau resolver kustom) | Menampilkan TTL dan waktu respons; resolver kustom bisa disimpan |
| Port Scan | Pindai TCP connect pada satu port, rentang, atau preset (web, mail, database, remote access); deteksi layanan umum dan banner grabbing; konkurensi dan timeout bisa diatur | Status terbuka, tertutup, atau tersaring per port; progres dan estimasi sisa waktu tampil; bisa dibatalkan; hasil bisa diekspor |
| Whois | Data domain dan IP; otomatis memilih server whois yang sesuai; mengikuti rujukan registrar | Teks mentah dan ringkasan (registrar, tanggal kedaluwarsa, name server) |
| IP Saya & Lokasi IP | Menampilkan IP publik perangkat (IPv4 dan IPv6) dan IP lokalnya, atau perkiraan lokasi sebuah IP atau domain: negara, provinsi, kota, penyedia jaringan (ASN), nama host, zona waktu, koordinat dengan radius | Permintaan hanya dikirim saat tombol ditekan; IP privat ditolak di perangkat; kota yang tidak diketahui ditulis apa adanya dan titik tengah negara tidak ditampilkan sebagai koordinat |
| Bendera negara IP | Bendera negara di samping alamat IP publik (Ping, Trace Route, DNS, Port Scan, Whois) lewat API geolokasi online api.country.is; bisa dimatikan di Pengaturan | IP privat, loopback, link-local, CGNAT, dan multicast tidak pernah dikirim; kegagalan API tidak mengganggu alat |
| Telnet | Koneksi TCP interaktif ke host dan port (bawaan 23) dengan terminal bergaya xterm; negosiasi opsi Telnet dasar; juga berfungsi sebagai uji koneksi port mentah | Input dan output waktu nyata; salin dan tempel; peringatan bahwa Telnet tidak terenkripsi muncul sebelum terhubung; sesi bisa disimpan ke log |
| SSH dan SFTP | Shell interaktif lewat SSH (password atau private key ed25519/ECDSA/RSA dengan passphrase) dengan terminal xterm, plus penjelajah berkas SFTP di koneksi yang sama: telusuri, unggah, unduh, ganti nama, hapus, buat folder | Host key diverifikasi (SHA-256) dan disimpan sebagai host dikenal; host key yang berubah memunculkan peringatan keras; kredensial bisa disimpan di keychain OS dan tidak pernah masuk database atau riwayat; transfer menampilkan progres dan bisa dibatalkan |
| HTTP Benchmark (khusus desktop) | Uji beban HTTP/HTTPS seperti wrk: sejumlah koneksi keep-alive mengirim permintaan terus-menerus selama durasi tertentu; metode, header, dan body bisa diatur; opsi abaikan sertifikat TLS | Batas keras di Rust: maksimal 64 koneksi dan 30 detik per uji; konfirmasi kepemilikan server setiap kali mulai; tampil permintaan/detik per detik, latensi rata-rata, simpangan baku, maks, p50/p75/p90/p99, jumlah per kode status, dan galat per jenis; tidak tampil dan tidak dikompilasi di iOS dan Android |
| Speed Test | Ping, jitter, kecepatan download dan upload ke server yang dikelola pengguna: LibreSpeed atau server web biasa (URL download, upload, ping) dan server iperf3 (TCP); profil server disimpan lokal, tanpa server bawaan | Jalan di desktop, iOS, dan Android; batas keras di Rust 16 stream dan 30 detik per arah; batas data per arah opsional untuk data seluler; kecepatan tampil tiap 250 ms; pemanasan TCP tidak dihitung (HTTP); fase yang gagal tidak menghentikan fase lain; hanya satu uji berjalan sekaligus |
| LAN Scan | Temukan perangkat aktif di subnet saat ini lewat ping sweep dan mDNS; tampilkan IP, nama host, dan MAC bila platform mengizinkan | Minta izin jaringan lokal di iOS; subnet terdeteksi otomatis |
| Kalkulator Subnet | Hitung network, broadcast, netmask, wildcard, rentang host, jumlah host, dan jenis alamat dari IP dengan prefix atau netmask (IPv4), serta rentang alamat dan bentuk penuh (IPv6); bagi subnet menjadi subnet yang lebih kecil; buka hasilnya di LAN Scan | Berjalan tanpa koneksi di semua platform; /31 dan /32 dihitung tanpa broadcast; pembagian besar hanya menampilkan 256 subnet pertama; LAN Scan hanya ditawarkan untuk IPv4 /20 atau lebih kecil dan tidak dimulai otomatis |
| Wi-Fi Analyzer (macOS, Windows, Android) | Pindai access point di sekitar dan tunjukkan mana yang tumpang tindih: grafik saluran per band (2.4, 5, 6 GHz) dengan lebar kanal sebenarnya, daftar jaringan yang menimpa jaringan yang sedang tersambung (saluran sama atau tumpang tindih sebagian, dengan tingkat berdasarkan kuat sinyal), rating saluran dan saran saluran paling sepi; koneksi Wi-Fi perangkat ini dengan sinyal dalam dBm dan kesimpulan kualitasnya (sangat bagus, bagus, cukup, kurang bagus); scan sekali atau pantau terus | Lebar dan pusat kanal dibaca dari information element (HT/VHT/HE/EHT); izin Lokasi diminta oleh sistem operasi untuk daftar Wi-Fi dan hanya dipakai di perangkat; tidak ada di iOS (tanpa API publik) |
| My Server List | Simpan server (nama, host, port, grup, catatan, tag); impor dan ekspor CSV atau JSON; jalankan semua alat dari satu entri | Data tersimpan lokal; urutan dan grup bisa diubah |
| Recent Tasks | Riwayat semua tugas dengan hasil lengkap; jalankan ulang, bagikan, hapus | Disimpan lokal; batas retensi bisa diatur |

### Ekspor

Ekspor hasil ke teks, CSV, atau PDF untuk laporan.

## Kebutuhan non-fungsional

| Area | Kebutuhan |
|---|---|
| Privasi dan kedaulatan data | Tanpa telemetri atau analitik pihak ketiga; semua hasil tugas dan daftar server disimpan lokal di perangkat; satu-satunya data yang keluar adalah alamat IP publik yang dikirim ke api.country.is untuk bendera negara (bisa dimatikan) dan untuk IP Saya & Lokasi IP (hanya saat dijalankan pengguna) |
| Keamanan data | Database SQLite biasa (tanpa enkripsi tingkat aplikasi) di direktori data aplikasi yang dilindungi OS (iOS Data Protection, Android file-based encryption, profil pengguna di desktop); aplikasi tidak menyimpan kredensial; SQLCipher bisa ditambahkan di v1.x |
| Penggunaan yang sah | Peringatan penggunaan pada peluncuran pertama; batas konkurensi Port Scan dan LAN Scan secara bawaan; Telnet menampilkan peringatan bahwa lalu lintas tidak terenkripsi |
| Kepatuhan | Selaras dengan UU PDP dan ketentuan SPBE; kebijakan privasi singkat di aplikasi dan di halaman toko yang menyatakan data disimpan lokal tanpa enkripsi tingkat aplikasi, serta IP publik dikirim ke api.country.is bila bendera negara aktif atau IP Saya & Lokasi IP dijalankan |
| Performa | Antarmuka tetap responsif saat tugas berjalan (tugas di runtime async terpisah); pembatalan tugas kurang dari 1 detik; Port Scan tidak menghabiskan baterai atau menahan layar menyala tanpa izin |
| Offline | Aplikasi terbuka dan menampilkan riwayat tanpa koneksi; alat yang butuh jaringan menampilkan pesan jelas |
| Aksesibilitas dan UI | Tema terang dan gelap; ukuran teks mengikuti sistem; bahasa Indonesia dan Inggris; target sentuh minimal 44 px di mobile |
| Ukuran dan pembaruan | Pembaruan otomatis di desktop (Tauri updater); versi minimum OS ditetapkan sebelum rilis |
| Kualitas | Pengujian unit untuk crate Rust; uji manual per platform tiap rilis; build reproducible lewat CI |
| Akses | Tanpa akun dan tanpa login; tidak ada data pribadi pengguna yang dikumpulkan |

## Arsitektur dan tech stack

UI Vue memanggil perintah Tauri; shell meneruskannya ke crate `netkit`, yang menjalankan tiap alat dan mengirim hasilnya bertahap lewat `ipc::Channel`. Setiap tugas memakai `CancellationToken` sehingga bisa dihentikan kurang dari 1 detik. Bagian yang butuh akses sistem di mobile dipenuhi plugin native kecil bila perlu.

| Lapisan | Pilihan | Alasan |
|---|---|---|
| Shell dan build | Tauri 2 | Satu proyek untuk iOS, Android, Windows, macOS; aplikasi kecil tanpa Electron |
| Core jaringan | Rust: tokio, tokio-util, hickory-resolver (DNS), socket2 (ICMP datagram), mdns-sd | Satu logika dipakai semua platform; konkurensi Port Scan lewat semaphore |
| Telnet | tokio TcpStream dengan negosiasi IAC minimal, dialirkan ke xterm.js | Terminal interaktif tanpa dependensi native |
| SSH | russh (backend kripto ring) dan russh-sftp; keyring-core dengan store native per platform | Rust murni, jalan di keempat platform; satu koneksi untuk shell dan SFTP |
| UI | Vue 3 + Vite, TypeScript, Tailwind, shadcn-vue, Pinia, vue-router, vue-i18n, xterm.js | Vue sudah dikuasai tim; tanpa lapisan meta-framework karena Tauri hanya memuat file statis |
| Penyimpanan | SQLite (rusqlite, bundled) | Offline, tanpa server |
| Plugin Tauri | dialog, fs, clipboard-manager, os, opener, updater (desktop) | Ekspor berkas, salin hasil, deteksi platform, pembaruan otomatis |
| Plugin native | Swift (iOS) dan Kotlin (Android), hanya bila prototipe membuktikan perlu | ICMP dan izin Local Network |

### Struktur repositori

- `crates/netkit`: modul alat dan antarmuka bersama, diuji tanpa UI.
- `src-tauri`: perintah Tauri, penyimpanan SQLite, dan plugin native.
- `app`: UI Vue 3 + Vite.

### Model data (SQLite)

| Tabel | Kolom utama |
|---|---|
| servers | id, nama, host, port, grup, tag, catatan, urutan |
| tasks | id, jenis, target, parameter, status, waktu mulai, durasi, hasil |
| settings | kunci, nilai (tema, bahasa, resolver, batas konkurensi, retensi) |

## Batasan dan strategi per platform

Desktop mendukung seluruh fitur; mobile punya batasan dari sistem operasi yang harus diterima di v1. Detail teknis di bawah perlu diverifikasi lewat prototipe sebelum dijanjikan ke pengguna.

| Fitur | Windows | macOS | iOS | Android |
|---|---|---|---|---|
| Ping (ICMP) | API ICMP bawaan (IcmpSendEcho), tanpa admin | Socket ICMP datagram tanpa root | Socket ICMP datagram | Socket ICMP datagram (diuji di M0); bila ditolak, fallback ke TCP ping |
| Trace Route | Didukung | Didukung | Didukung via ICMP datagram dengan TTL, perlu diuji | Terbatas; hasil bisa kurang lengkap |
| DNS, Whois | Penuh | Penuh | Penuh | Penuh |
| Port Scan, Telnet | Penuh | Penuh | Penuh | Penuh |
| LAN Scan | Ping sweep dan ARP | Ping sweep dan ARP | Perlu izin Local Network; tanpa tabel ARP, MAC tidak tersedia | Ping sweep; MAC dibatasi sejak Android 10; Android 17+ butuh izin jaringan lokal (Perangkat di sekitar) |
| Wi-Fi Analyzer | Native Wifi (wlanapi); Windows 11 24H2+ butuh Location services dan "Let desktop apps access your location" | CoreWLAN; tanpa izin Lokasi nama jaringan dan BSSID disembunyikan (macOS 14+), analisis saluran tetap jalan | Tidak tersedia (tanpa API publik), alat disembunyikan | WifiManager lewat plugin Kotlin; butuh izin lokasi presisi dan Lokasi aktif; sistem membatasi 4 scan per 2 menit, jadi pantau paling cepat tiap 30 detik |

### Strategi

- Semua alat diimplementasikan di crate Rust `netkit` dengan satu antarmuka; bagian yang bergantung platform dibungkus di belakang trait, dengan plugin Swift dan Kotlin kecil hanya jika perlu.
- Fitur yang tidak tersedia di suatu platform disembunyikan atau diberi keterangan jelas, bukan gagal diam-diam.

## UX dan navigasi

Beranda berupa daftar menu seperti iNetTools Pro, dengan tambahan Telnet. Di desktop, menu menjadi sidebar dan hasil tampil di panel kanan.

| Layar | Isi |
|---|---|
| Beranda | Daftar alat: Ping, Trace Route, DNS Lookup, Port Scan, Whois, IP Saya & Lokasi IP, Telnet, LAN Scan, Kalkulator Subnet, Wi-Fi Analyzer (bila didukung platform), My Server List, Recent Tasks |
| Layar alat | Isian target, opsi lanjutan yang bisa dilipat, tombol mulai dan berhenti, hasil bertahap, tombol salin, bagikan, dan simpan ke My Server List |
| Port Scan | Target, preset port atau rentang, kecepatan; tabel hasil dengan status per port dan banner |
| Telnet | Terminal penuh, isian host dan port, tombol sambung dan putus, tombol kontrol (Ctrl, Esc, Tab) di mobile |
| My Server List | Daftar dengan grup dan pencarian; tiap entri membuka menu semua alat |
| Pengaturan | Tema, bahasa, resolver DNS, batas konkurensi, retensi riwayat, impor dan ekspor |

Desain visual dibuat di Figma sebelum implementasi UI final; komponen mengikuti shadcn-vue agar konsisten di semua platform.

## Distribusi, rilis, dan CI/CD

Aplikasi dirilis publik di App Store dan Play Store lewat akun pengembang personal (non-organisasi); installer desktop dibagikan dari situs unduhan.

| Platform | Distribusi awal | Distribusi publik |
|---|---|---|
| iOS | TestFlight | App Store lewat akun Apple Developer personal (non-organisasi) |
| Android | Uji tertutup di Google Play, atau APK untuk beta | Google Play lewat akun pengembang personal |
| Windows | Installer MSI atau NSIS dari situs unduhan, ditandatangani | Microsoft Store (opsional) |
| macOS | DMG bertanda tangan dan ternotarisasi | Mac App Store (opsional) |

### CI/CD

- Repositori monorepo: crate `netkit`, aplikasi Tauri, dan UI Vue.
- Setiap PR menjalankan uji unit Rust, clippy, type-check dan build UI, serta build APK Android (tanpa tanda tangan) dan build simulator iOS.
- Pipeline rilis desktop (`.github/workflows/release.yml`) membangun macOS (Apple silicon dan Intel) dan Windows pada setiap tag `v*`, lalu menerbitkan installer dan `latest.json` sebagai GitHub Release di repo ini (`manusiakemos/tabalong-nettools`, publik, lisensi MIT). Pipeline rilis mobile (`.github/workflows/release-mobile.yml`) pada tag yang sama membangun AAB dan APK Android bertanda tangan upload key serta IPA iOS, lalu mengunggahnya ke jalur *Internal testing* Google Play (sebagai draft) dan TestFlight bila secret-nya ada. Panduan: `docs/release-mobile.md`; teks halaman toko dan jawaban formulir privasi: `docs/store-listing.md`.
- Penandatanganan: sertifikat Apple Developer, keystore Android, dan sertifikat penandatanganan kode Windows dikelola di rahasia CI, bukan di repositori.
- Pembaruan otomatis desktop lewat Tauri updater dari `releases/latest/download/latest.json` di repo ini; paket ditandatangani dengan kunci updater dan diverifikasi aplikasi sebelum dipasang. Panduan: `docs/release.md`.

## Roadmap

Setiap fase berakhir di satu gerbang; fase berikutnya dimulai setelah gerbang terpenuhi. Prototipe M0 menentukan apakah Tauri 2 cukup untuk mobile atau UI mobile dialihkan ke Flutter dengan core `netkit` yang sama. Lamanya fase adalah estimasi awal untuk satu sampai dua pengembang dan dikoreksi setelah M0.

| Fase | Isi | Gerbang |
|---|---|---|
| M0 - Prototipe | Kerangka proyek (Cargo workspace, `crates/netkit`, `src-tauri`, `app` Vue + Vite), `tauri ios init` dan `tauri android init`; abstraksi tugas (`TaskEvent`, `CancellationToken`, `task_start` / `task_cancel` lewat `ipc::Channel`); Ping (ICMP datagram, Windows ICMP, TCP ping) dan DNS Lookup; prototipe LAN Scan dengan izin Local Network iOS | Ping dan DNS jalan dan bisa dibatalkan di keempat platform, termasuk perangkat asli |
| M1 - Core | Trace Route, Port Scan (preset, banner, semaphore, estimasi sisa waktu), Whois (rujukan IANA lalu registrar), Telnet (IAC dasar), LAN Scan lengkap; uji unit | `cargo test -p netkit` hijau; semua alat jalan di desktop |
| M2 - Aplikasi | Semua layar (sidebar desktop, daftar menu mobile), My Server List (impor/ekspor CSV/JSON), Recent Tasks (jalankan ulang, bagikan, retensi), ekspor txt/csv/pdf, tema, i18n, peringatan penggunaan | Uji fitur inti lolos di 4 platform; uji tertutup Google Play dimulai |
| M3 - Rilis | CI build 4 target, penandatanganan, updater desktop, kebijakan privasi, pengajuan ke toko | Aplikasi tersedia di App Store, Play Store, dan situs unduhan |

Uji tertutup Google Play (minimal 12 penguji, 14 hari) dimulai di akhir M2 agar selesai bersamaan dengan M3.

## Risiko

| Risiko | Dampak | Mitigasi |
|---|---|---|
| Tauri 2 di mobile lebih muda daripada di desktop; sebagian kebutuhan sistem butuh plugin native | Jadwal mobile bisa mundur | Prototipe Ping dan LAN Scan di iOS dan Android pada M0; bila gagal, cadangan: UI mobile memakai Flutter dengan crate `netkit` yang sama |
| Android mungkin menolak socket ICMP datagram di sebagian perangkat | Ping dan Trace Route kurang lengkap | Fallback TCP ping; jelaskan batasan di UI |
| iOS membatasi LAN Scan | Daftar perangkat tidak lengkap, MAC tidak tersedia | Minta izin Local Network; jelaskan batasan di UI |
| Penyalahgunaan Port Scan oleh pengguna publik terhadap jaringan pihak lain | Risiko hukum dan reputasi | Peringatan penggunaan, batas konkurensi bawaan, tanpa fitur serangan |
| Database lokal tanpa enkripsi tingkat aplikasi | Daftar server bisa terbaca bila perangkat dibobol | Andalkan perlindungan data OS; aplikasi tidak menyimpan kredensial; kebijakan privasi menyatakannya dengan jujur; SQLCipher di v1.x |
| Akun toko personal: nama penjual yang tampil adalah nama pribadi, bukan Pemkab | Pengguna bisa salah mengira status aplikasi; tanggung jawab penerbit ada di nama pribadi | Deskripsi toko menyatakan status aplikasi dengan jelas; kebijakan privasi disiapkan; akun bisa dipindah ke organisasi nanti bila diperlukan |
| Bendera negara IP memakai API pihak ketiga (api.country.is) | IP publik target diketahui pihak luar; layanan bisa lambat, membatasi laju, atau berhenti | Hanya IP publik, bisa dimatikan di Pengaturan, cache di memori, kegagalan diabaikan tanpa mengganggu alat; dinyatakan di kebijakan privasi |
| Lokasi IP hanya perkiraan dan kadang tanpa kota | Pengguna bisa salah menyimpulkan lokasi | Keterangan akurasi selalu tampil di hasil; radius koordinat ditampilkan; tidak ada kota tebakan |
| Telnet tidak terenkripsi | Kredensial bisa terbaca di jaringan | Peringatan sebelum terhubung; SSH tersedia sebagai pengganti yang terenkripsi |
| Kredensial SSH tersimpan | Password atau private key bisa dicuri bila tersimpan sembarangan | Disimpan hanya di keychain OS (Keychain, Credential Manager, Keystore), tidak pernah di SQLite atau riwayat tugas; host key diverifikasi dan perubahan host key diperingatkan |
| Akun Google Play personal yang dibuat setelah 13 November 2023 wajib uji tertutup dengan minimal 12 penguji selama 14 hari berturut-turut sebelum bisa mengajukan produksi | Rilis Android publik tertunda minimal 14 hari bila uji terlambat dimulai | Daftar akun sekarang; mulai uji tertutup di akhir M2 dengan 15 sampai 20 penguji; uji berjalan bersamaan dengan M3 |
| HTTP Benchmark disalahgunakan untuk membanjiri server orang lain | Risiko hukum dan reputasi | Khusus desktop; batas keras 64 koneksi dan 30 detik di Rust; konfirmasi kepemilikan setiap kali mulai; ketentuan penggunaan menyebutnya |
| Toko aplikasi bisa menolak atau meninjau ketat alat pemindai port dan LAN | Rilis publik tertunda atau ditolak | Deskripsi toko menjelaskan penggunaan sah; peringatan penggunaan; hanya TCP connect dan ping, tanpa fitur serangan |

## Keputusan dan asumsi

Keputusan berasal dari Hafiz; asumsi dibuat agar rencana lengkap dan bisa diubah kapan saja.

| Hal | Isi | Jenis |
|---|---|---|
| Nama aplikasi | Tabalong NetTools | Keputusan |
| Server Monitor | Dihapus dari produk; tanpa pemantauan dan notifikasi | Keputusan |
| Fitur internal Pemkab | Login SSO, preset server Pemkab, dan backend dihapus; aplikasi murni alat publik | Keputusan |
| Speed Test | Masuk di semua platform dengan endpoint dari pengguna (LibreSpeed, URL HTTP sendiri, atau iperf3); tidak ada server bawaan agar tidak ada aliran data baru ke pihak ketiga | Keputusan |
| Stack UI | Vue 3 + Vite tanpa Nuxt | Keputusan |
| Penyimpanan lokal | SQLite biasa di v1; SQLCipher ditunda ke v1.x | Keputusan |
| Bendera negara IP | Lewat API online api.country.is (bukan database offline), dengan sakelar untuk mematikannya | Keputusan |
| IP Saya & Lokasi IP | Satu alat dengan sumber api.country.is saja, walau kota kadang kosong, agar tidak ada pihak ketiga baru | Keputusan |
| Kalkulator Subnet | Dihitung di UI (TypeScript), bukan tugas di `netkit`; VLSM, supernetting, dan konversi biner tidak masuk | Keputusan |
| HTTP Benchmark | Masuk sebagai alat khusus desktop dengan batas 64 koneksi dan 30 detik; tidak ada di mobile | Keputusan |
| Wi-Fi Analyzer | Masuk untuk macOS, Windows, dan Android sekaligus; scan sekali atau pantau terus; tidak ada di iOS | Keputusan |
| Distribusi pembaruan desktop | GitHub Releases di repo ini, bukan RustFS | Keputusan |
| Kode sumber | Repo publik dengan lisensi MIT, karena aplikasi ini alat publik tanpa bagian internal | Keputusan |
| Akun toko aplikasi | Akun Apple Developer personal (non-organisasi) | Keputusan |
| Akun Google Play | Akun pengembang personal, sama seperti Apple | Keputusan |
| Jenis rilis | Publik di toko aplikasi, bukan internal | Asumsi dari keputusan di atas |
| Model aplikasi | Gratis penuh; tanpa versi Pro dan tanpa pembelian dalam aplikasi | Keputusan |
| Prioritas | Rilis pertama secepat mungkin; fitur yang tidak mendesak ditunda | Keputusan |

Sumber: App testing requirements for new personal developer accounts (Google Play Console Help)
