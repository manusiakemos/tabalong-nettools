# Bahan halaman toko dan formulir kepatuhan

Teks siap tempel untuk Google Play Console dan App Store Connect. Batas panjang tiap kolom sudah
dicek. Bagian yang berupa keputusan (bukan sekadar teks) ditandai **Perlu diputuskan**.

## Tautan

| Kolom | Nilai |
|---|---|
| Kebijakan privasi | https://nettools.tabalongkab.go.id/privasi (EN: https://nettools.tabalongkab.go.id/en/privacy) |
| Ketentuan penggunaan | https://nettools.tabalongkab.go.id/ketentuan |
| Situs / dukungan | https://nettools.tabalongkab.go.id |
| Kode sumber | https://github.com/manusiakemos/tabalong-nettools |

Kedua toko memeriksa bahwa URL kebijakan privasi bisa dibuka. Pastikan domain situs sudah aktif
sebelum mengajukan.

## Teks

### Nama (Play maks. 30, App Store maks. 30)

`Tabalong NetTools`

### Subjudul App Store (maks. 30)

- ID: `Alat diagnostik jaringan`
- EN: `Network diagnostic tools`

### Deskripsi singkat Google Play (maks. 80)

- ID: `Ping, Trace Route, DNS, Port Scan, Whois, Telnet, LAN Scan. Data tetap lokal.`
- EN: `Ping, traceroute, DNS, port scan, whois, telnet, LAN scan. Data stays local.`

### Kata kunci App Store (maks. 100, dipisah koma)

- ID: `ping,traceroute,dns,port scan,whois,telnet,ssh,sftp,lan,jaringan,ip,server,diagnostik`
- EN: `ping,traceroute,dns,port scan,whois,telnet,ssh,sftp,lan,network,ip,server,diagnostic`

### Deskripsi lengkap (ID)

```text
Tabalong NetTools menyatukan alat diagnostik jaringan dalam satu aplikasi gratis, tanpa akun dan tanpa iklan.

ALAT
• Ping: cek apakah host menjawab, dengan latensi min, rata-rata, maks, jitter, dan paket hilang.
• Trace Route: lihat jalur hop menuju host, lengkap dengan nama dan latensi tiap hop.
• DNS Lookup: record A, AAAA, CNAME, MX, NS, TXT, SOA, dan PTR, dengan resolver sistem, 1.1.1.1, 8.8.8.8, atau resolver Anda sendiri.
• Port Scan: periksa port TCP yang terbuka, dengan preset web, mail, database, dan akses jarak jauh, serta banner layanan.
• Whois: data pendaftaran domain dan IP, mengikuti rujukan registrar.
• IP Saya & Lokasi IP: lihat IP publik Anda dan perkiraan lokasi serta penyedia jaringan sebuah IP atau domain.
• Telnet: terminal TCP interaktif untuk perangkat jaringan dan uji port.
• SSH: terminal aman dan transfer berkas SFTP, dengan kredensial tersimpan di keychain sistem.
• LAN Scan: temukan perangkat aktif di jaringan Wi-Fi atau kantor Anda.
• Kalkulator Subnet: hitung rentang IP, netmask, dan jumlah host, atau bagi sebuah subnet, tanpa koneksi.

DATA ANDA
Hasil pemeriksaan, daftar server, dan pengaturan disimpan hanya di perangkat. Tidak ada akun, telemetri, maupun analitik. Bendera negara di samping IP publik diambil dari api.country.is dan bisa dimatikan. IP Saya & Lokasi IP memakai layanan yang sama, hanya saat Anda menjalankannya. IP lokal tidak pernah dikirim.

LAINNYA
• Simpan server favorit dan jalankan alat apa pun darinya.
• Riwayat tugas: jalankan ulang, bagikan, atau hapus.
• Ekspor hasil ke teks, CSV, atau PDF.
• Tema terang dan gelap, bahasa Indonesia dan Inggris.

PENGGUNAAN YANG SAH
Port Scan dan LAN Scan hanya untuk jaringan dan server milik Anda sendiri atau yang pemiliknya sudah memberi izin. Aplikasi hanya melakukan koneksi TCP biasa dan ping, tanpa fitur serangan.

Kode sumber terbuka (MIT): github.com/manusiakemos/tabalong-nettools
```

### Full description (EN)

```text
Tabalong NetTools brings network diagnostic tools together in one free app, with no account and no ads.

TOOLS
• Ping: check whether a host answers, with min, average and max latency, jitter and packet loss.
• Trace Route: see the hops to a host, with the name and latency of each hop.
• DNS Lookup: A, AAAA, CNAME, MX, NS, TXT, SOA and PTR records, using the system resolver, 1.1.1.1, 8.8.8.8 or your own.
• Port Scan: find open TCP ports, with web, mail, database and remote-access presets and service banners.
• Whois: registration data for domains and IP addresses, following registrar referrals.
• My IP & IP Location: see your public IP, and the approximate location and network provider of an IP or domain.
• Telnet: an interactive TCP terminal for network devices and port checks.
• SSH: a secure terminal and SFTP file transfer, with credentials kept in the system keychain.
• LAN Scan: find active devices on your Wi-Fi or office network.
• Subnet Calculator: work out IP ranges, netmasks and host counts, or split a subnet, offline.

YOUR DATA
Results, saved servers and settings stay on your device. There is no account, telemetry or analytics. Country flags next to public IP addresses come from api.country.is and can be turned off. My IP & IP Location uses the same service, only when you run it. Local addresses are never sent.

MORE
• Save servers and run any tool from them.
• Task history: run again, share or delete.
• Export results as text, CSV or PDF.
• Light and dark themes, Indonesian and English.

LAWFUL USE
Use Port Scan and LAN Scan only on networks and servers you own or have permission to test. The app only makes ordinary TCP connections and pings; it has no attack features.

Open source (MIT): github.com/manusiakemos/tabalong-nettools
```

### Promotional text App Store (maks. 170)

- ID: `Ping, Trace Route, DNS, Port Scan, Whois, Telnet, SSH, dan LAN Scan dalam satu aplikasi. Gratis, tanpa akun, dan hasilnya tersimpan di perangkat Anda.`
- EN: `Ping, traceroute, DNS, port scan, whois, telnet, SSH and LAN scan in one app. Free, no account, and your results stay on your device.`

## Kategori dan rating

| Kolom | Google Play | App Store |
|---|---|---|
| Kategori | Tools | Utilities (sekunder: Developer Tools) |
| Harga | Gratis, tanpa pembelian dalam aplikasi | Gratis |
| Iklan | Tidak ada | - |
| Rating konten | Kuesioner IARC: utilitas, tanpa konten buatan pengguna, tanpa interaksi antarpengguna | Semua jawaban "None", hasilnya 4+ |
| Target usia | 18+ (alat teknis; menghindari aturan aplikasi anak) | - |

## Formulir privasi

**Perlu diputuskan:** jawaban di bawah adalah rekomendasi berdasarkan perilaku aplikasi saat ini.
Selain koneksi alat itu sendiri, ada dua pengiriman ke api.country.is. Pertama, alamat IP *publik
target* untuk bendera negara; kami menganggapnya bukan data pengguna, dan fitur itu bisa dimatikan.
Kedua, IP Saya & Lokasi IP (di bawah).

**IP Saya & Lokasi IP (sejak versi setelah 0.6.0):** saat pengguna menekan **Lihat IP saya**, layanan
itu membaca IP publik *pengguna* dan mengembalikan perkiraan lokasinya. Google menggolongkan lokasi
yang disimpulkan dari IP sebagai "Approximate location", jadi formulir Data safety perlu diisi ulang
sebelum versi ini dirilis di Play (jawaban di bawah sudah disesuaikan). Apple hanya meminta
pernyataan bila data disimpan lebih lama daripada waktu melayani permintaan; country.is menyatakan
tidak mencatat permintaan (https://country.is). Kebijakan privasi di situs juga harus menyebut fitur
ini; berkasnya ada di repo situs, bukan di sini.

**Asisten AI (BYOK, sejak 0.2.0):** mati secara bawaan. Bila pengguna menyalakannya dan memasukkan
kunci API miliknya sendiri, pertanyaan dan konteks yang ia lampirkan dikirim langsung ke penyedia
pilihannya, dengan persetujuan per penyedia sebelum pengiriman pertama (Apple 5.1.2(i)). Data ini
dikirim atas tindakan pengguna ke layanan yang ia konfigurasikan sendiri, bukan ke kita. **Perlu
diputuskan sebelum rilis:** apakah dinyatakan di Data safety Play sebagai "Pesan/konten lain yang
dibuat pengguna, dibagikan, opsional" dan di App Privacy sebagai "Other User Content, not linked,
not used for tracking". Rekomendasi: nyatakan, karena lebih aman bagi peninjauan.

### Google Play: Data safety

- Apakah aplikasi mengumpulkan atau membagikan data pengguna yang diwajibkan? **Ya**, satu jenis:
  *Location > Approximate location* (dari alamat IP, untuk IP Saya & Lokasi IP).
  - Dikumpulkan: ya, diproses sementara (*ephemeral*), opsional, tujuan *App functionality*.
  - Dibagikan: tidak; pengirimannya atas tindakan pengguna sendiri.
- Apakah data dienkripsi saat transit? **Ya** (HTTPS).
- Penghapusan data: semua data lokal terhapus saat aplikasi dihapus; riwayat bisa dihapus di aplikasi.

### App Store: App Privacy

- **Data Not Collected** (country.is tidak menyimpan IP setelah permintaan dijawab).
- Pelacakan (App Tracking Transparency): tidak ada.

## Izin yang perlu dijelaskan

| Izin | Platform | Penjelasan untuk reviewer |
|---|---|---|
| `ACCESS_LOCAL_NETWORK` (Perangkat di sekitar) | Android 17+ | Dipakai LAN Scan, Ping, Port Scan, dan Telnet ke alamat di jaringan lokal pengguna. Tidak dipakai untuk lokasi. |
| `CHANGE_WIFI_MULTICAST_STATE` | Android | Menerima jawaban mDNS saat LAN Scan untuk menampilkan nama perangkat. |
| `ACCESS_FINE_LOCATION`, `ACCESS_COARSE_LOCATION`, `CHANGE_WIFI_STATE` | Android | Wi-Fi Analyzer (sejak 0.6.0): Android hanya memberikan hasil scan Wi-Fi bila aplikasi punya izin lokasi presisi dan Lokasi aktif. Izin diminta saat pengguna menekan Scan di Wi-Fi Analyzer, bukan saat aplikasi dibuka. Lokasi perangkat tidak dibaca, disimpan, atau dikirim; hasil scan (nama jaringan, BSSID, saluran, sinyal) hanya ditampilkan di perangkat dan disimpan di Recent Tasks lokal. Play Console: isi deklarasi izin lokasi (foreground saja, bukan background) dan Data safety: lokasi **tidak dikumpulkan** karena data tidak keluar dari perangkat (lokasi perkiraan dari IP dinyatakan terpisah, lihat Data safety). |
| Local Network (`NSLocalNetworkUsageDescription`, `NSBonjourServices`) | iOS | Sama: LAN Scan dan alat lain ke perangkat di jaringan lokal. |

## Catatan untuk reviewer (App Review Information / Play)

Pengajuan App Store pertama (versi 0.1.2) dijawab Apple dengan *Guideline 2.1 - Information Needed*:
mereka meminta rekaman layar dari perangkat fisik dan tujuh jawaban di bawah. Teks yang sama dipakai
untuk dua hal: balasan ke reviewer di App Store Connect, dan kolom *Notes* di *App Review
Information*, supaya pengajuan berikutnya tidak ditanya lagi. Untuk Google Play cukup paragraf 2 dan 3.

Sebelum menempel, isi bagian dalam kurung siku.

- **Server SSH uji.** Reviewer memakai server demo publik `test.rebex.net` (user `demo`, password
  `password`, dipublikasikan Rebex di https://test.rebex.net/). Shell-nya virtual dengan perintah
  terbatas (`ls`, `help`), dan SFTP hanya baca: file bisa dilihat dan diunduh, unggah ditolak. Sudah
  dicoba dengan klien SSH aplikasi (Desember 2026). Server ini milik pihak ketiga, jadi cek dulu masih
  hidup sebelum mengajukan. Jangan pernah memberi reviewer akses ke server produksi; bila nanti perlu
  server sendiri, pakai VM sekali pakai dengan user tanpa sudo, dan jangan tulis kredensialnya di repo
  ini karena repo publik.
- **Jaringan internal di video.** Server dan subnet kantor yang hanya bisa dijangkau lewat VPN boleh
  muncul di video, tapi jangan dijadikan langkah uji untuk reviewer.
- **Rekaman layar.** Rekam dari iPhone (Control Center > Screen Recording) dengan build yang diajukan,
  pada iOS terbaru, mulai dari home screen. Durasinya sekitar 2 menit, dengan urutan:
  1. Buka aplikasi. Terima ketentuan dan izin Local Network.
  2. Ping `1.1.1.1`.
  3. DNS Lookup `example.com`.
  4. Trace Route `1.1.1.1`.
  5. Port Scan ke router sendiri dengan preset web.
  6. LAN Scan di Wi-Fi: tunjukkan tab Aktif, lalu tab Kosong.
  7. SSH ke `test.rebex.net` (atau server sendiri), jalankan `ls`, lalu buka SFTP.
  8. Telnet ke `test.rebex.net` port 22 (banner SSH muncul), lalu Whois `example.com`.
  9. Recent Tasks: buka satu hasil, lalu Ekspor.
  10. Pengaturan: tema dan bahasa.
- Di *App Review Information*, *Sign-in required* tidak dicentang.

```text
Thank you for the review. Answers below; the same text is in App Review Information > Notes.

1. Screen recording
Attached: recorded on an iPhone [MODEL] running iOS [VERSION], starting from launch. The app has no account registration or login, no user-generated content, and no paid content.

2. Purpose and target audience
Tabalong NetTools is a network diagnostic utility for IT staff, system administrators, and technically minded users who look after their own networks and servers. It puts the standard troubleshooting tools in one app: ping, traceroute, DNS lookup, TCP port check, whois, telnet, SSH/SFTP, and a local network (LAN) scan. A typical use is checking from a phone whether a server or router is reachable, which services answer on it, or which IP addresses on an office subnet are still unused before assigning one to a new machine. Results, saved servers, and settings stay on the device.

Local network access is used only when the user runs a tool against an address on their own network (for example LAN Scan, or a ping to the router). Port Scan makes ordinary TCP connections to ports the user chooses, limited in concurrency by default, and the app shows a lawful-use notice on first launch. There are no attack or exploitation features.

3. How to use the main features
No login or setup is needed; every tool works right after install.
- Ping: open Ping, enter 1.1.1.1, tap Start.
- DNS Lookup: enter example.com, tap Start.
- Trace Route: enter 1.1.1.1, tap Start.
- Whois: enter example.com, tap Start.
- My IP & IP Location: leave the field empty and tap Show my IP, or enter 8.8.8.8 and tap Find location.
- LAN Scan: connect to Wi-Fi, open LAN Scan, tap Start (the subnet is detected automatically). When the scan finishes, the "Free" tab lists addresses that did not answer. The recording shows a scan of our office network over VPN; on any Wi-Fi network you will see your own devices.
- Port Scan: enter a host you own (for example your router's address) and choose the "web" preset.
- Telnet: enter host test.rebex.net, port 22, tap Connect. The server's SSH greeting appears in the terminal.
- SSH/SFTP: open SSH, enter host test.rebex.net, port 22, username demo, password password, tap Connect and accept the host key. Run "ls" in the terminal (the server has a limited demo shell; type "help" for its commands). Open the Files tab to browse and download readme.txt over SFTP. This is Rebex's public test server (https://test.rebex.net/); it is read-only, so uploads are refused by the server.
- Recent Tasks keeps the history; every result can be exported as text, CSV, or PDF.
iOS asks for Local Network permission the first time a tool contacts an address on the local network.

4. External services
The app has no backend, account system, analytics, advertising, or payments. Network traffic goes only to the hosts the user enters, plus:
- DNS resolvers chosen by the user (system resolver by default; 1.1.1.1 or 8.8.8.8 optional).
- Public whois servers (starting at whois.iana.org) for Whois lookups.
- api.country.is, to show a country flag next to public IP addresses (can be turned off in Settings), and for My IP & IP Location, which shows the user's own public IP or the approximate location of an IP they enter, only when they tap the button. Local addresses are never sent, and the device location is not used.
- Optional AI assistant (off by default, bring your own key): when the user turns it on in Settings and adds their own API key, questions, the context they choose to attach (terminal output, selected text, or a tool result), and, inside an SSH session the user opened, the output of commands the assistant runs on that server (read-only commands automatically, anything else only after the user taps Run) are sent directly to the provider the user configured (for example OpenAI, Anthropic, Google Gemini, xAI Grok, or a local Ollama server). There is no NetTools server in between. Before the first request to each provider the app shows who will receive the data and asks for permission; nothing is sent if the user declines. Keys are stored in the system keychain.

5. Regional differences
The app works the same in every region where it is available. It is not offered in France because of encryption export documentation requirements; no feature changes by region.

6. Regulated industry or third-party material
Not applicable. The app is not in a regulated industry and contains no protected third-party content. It is open source under the MIT license (github.com/manusiakemos/tabalong-nettools).

7. In-App Purchase
None. The app is free, with no purchases, subscriptions, or ads.
```

## Sebelum mengajukan

- **Status penerbit (diputuskan):** aplikasi diterbitkan dari akun pengembang personal dan
  diposisikan sebagai alat independen. Halaman toko, catatan reviewer, dan layar Tentang tidak
  menyebut instansi pemerintah (pedoman App Store 5.1.1(ix) meminta aplikasi layanan pemerintah
  diajukan oleh badan hukum). Copyright di App Store Connect: `2026 Mahryan Rakhmatullah`. Bila tetap
  ditolak karena kewenangan, pindahkan ke akun organisasi (mitigasi di PRD).
- Tangkapan layar: Play minimal 2 per jenis perangkat; App Store untuk iPhone 6,9" saja (aplikasi iOS
  hanya untuk iPhone, `TARGETED_DEVICE_FAMILY = 1`; di iPad berjalan dalam mode kompatibilitas). Gambar aplikasi di repo situs (`src/assets/app/`) bisa dipakai sebagai dasar.
- Ikon 512 x 512 (Play) dan feature graphic 1024 x 500 (Play) ada di `store-assets/` (`play-icon-512.png`, `feature-graphic-1024x500.png`). Ikon dirender dari `app-icon-mobile.svg` (full-bleed; Play menambahkan sudut membulat sendiri). Ulangi dengan `store-assets/render.sh` bila SVG berubah; feature graphic memakai font Google Sans Flex.
