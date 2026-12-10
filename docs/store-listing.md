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
• Telnet: terminal TCP interaktif untuk perangkat jaringan dan uji port.
• SSH: terminal aman dan transfer berkas SFTP, dengan kredensial tersimpan di keychain sistem.
• LAN Scan: temukan perangkat aktif di jaringan Wi-Fi atau kantor Anda.

DATA ANDA
Hasil pemeriksaan, daftar server, dan pengaturan disimpan hanya di perangkat. Tidak ada akun, telemetri, maupun analitik. Bendera negara di samping IP publik diambil dari api.country.is dan bisa dimatikan; IP lokal tidak pernah dikirim.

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
• Telnet: an interactive TCP terminal for network devices and port checks.
• SSH: a secure terminal and SFTP file transfer, with credentials kept in the system keychain.
• LAN Scan: find active devices on your Wi-Fi or office network.

YOUR DATA
Results, saved servers and settings stay on your device. There is no account, telemetry or analytics. Country flags next to public IP addresses come from api.country.is and can be turned off; local addresses are never sent.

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
Satu-satunya data yang keluar dari perangkat selain koneksi alat itu sendiri adalah alamat IP
*publik target* (bukan IP atau identitas pengguna) yang dikirim ke api.country.is untuk bendera
negara. Kami menganggapnya bukan data pengguna; bila ragu, nyatakan sebagai berbagi data "Info
aplikasi dan performa" atau matikan fitur itu secara bawaan di versi mobile.

### Google Play: Data safety

- Apakah aplikasi mengumpulkan atau membagikan data pengguna yang diwajibkan? **Tidak**.
- Apakah data dienkripsi saat transit? Tidak relevan karena tidak ada data pengguna yang dikirim.
- Penghapusan data: semua data lokal terhapus saat aplikasi dihapus; riwayat bisa dihapus di aplikasi.

### App Store: App Privacy

- **Data Not Collected**.
- Pelacakan (App Tracking Transparency): tidak ada.

## Izin yang perlu dijelaskan

| Izin | Platform | Penjelasan untuk reviewer |
|---|---|---|
| `ACCESS_LOCAL_NETWORK` (Perangkat di sekitar) | Android 17+ | Dipakai LAN Scan, Ping, Port Scan, dan Telnet ke alamat di jaringan lokal pengguna. Tidak dipakai untuk lokasi. |
| `CHANGE_WIFI_MULTICAST_STATE` | Android | Menerima jawaban mDNS saat LAN Scan untuk menampilkan nama perangkat. |
| Local Network (`NSLocalNetworkUsageDescription`, `NSBonjourServices`) | iOS | Sama: LAN Scan dan alat lain ke perangkat di jaringan lokal. |

## Catatan untuk reviewer (App Review Information / Play)

```text
Tabalong NetTools is a network diagnostic utility (ping, traceroute, DNS, port scan, whois, telnet, LAN scan). No account or login is needed; every feature works right after install.

Local network access is used only when the user runs a tool against an address on their own network (for example LAN Scan, or a ping to the router). Port Scan makes ordinary TCP connections to ports the user chooses, limited in concurrency by default, and the app shows a lawful-use notice on first launch. There are no attack or exploitation features.

To try it: open Ping, enter 1.1.1.1 and tap Start; or open DNS Lookup and look up example.com.
```

## Sebelum mengajukan

- **Status penerbit (diputuskan):** aplikasi diterbitkan dari akun pengembang personal dan
  diposisikan sebagai alat independen. Halaman toko, catatan reviewer, dan layar Tentang tidak
  menyebut instansi pemerintah (pedoman App Store 5.1.1(ix) meminta aplikasi layanan pemerintah
  diajukan oleh badan hukum). Copyright di App Store Connect: `2026 Mahryan Rakhmatullah`. Bila tetap
  ditolak karena kewenangan, pindahkan ke akun organisasi (mitigasi di PRD).
- Tangkapan layar: Play minimal 2 per jenis perangkat; App Store untuk iPhone 6,9" saja (aplikasi iOS
  hanya untuk iPhone, `TARGETED_DEVICE_FAMILY = 1`; di iPad berjalan dalam mode kompatibilitas). Gambar aplikasi di repo situs (`src/assets/app/`) bisa dipakai sebagai dasar.
- Ikon 512 x 512 (Play) dan feature graphic 1024 x 500 (Play) dari `app-icon-mobile.svg` (full-bleed; Play menambahkan sudut membulat sendiri).
