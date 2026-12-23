# Kontrak IPC (UI Vue <-> src-tauri <-> netkit)

Semua nama field JSON memakai camelCase. Tipe TypeScript yang sama ada di `app/src/lib/ipc.ts`.

## Tugas (task)

```
invoke('task_start', { kind, target, params, onEvent: Channel<TaskEvent> }) -> string  // taskId
invoke('task_cancel', { taskId }) -> void
invoke('task_input', { taskId, data: number[] }) -> void   // Telnet dan SSH: byte dari terminal
invoke('task_resize', { taskId, cols, rows }) -> void      // Telnet (NAWS) dan SSH (window-change)
```

`kind`: `ping | traceroute | dns | portscan | whois | telnet | ssh | lanscan | httpbench | speedtest | wifi | ipinfo` (`httpbench` hanya desktop; di iOS/Android tugas langsung selesai dengan galat. `wifi` hanya macOS, Windows, dan Android; di platform lain tugas selesai dengan galat). Hanya satu `httpbench` dan satu `speedtest` boleh berjalan per aplikasi; `task_start` kedua ditolak. Di Recent Tasks, `params.url` dan `target` disimpan tanpa `user:password@`, dan header `Authorization`, `Proxy-Authorization`, `Cookie`, serta header yang namanya memuat token/secret/api-key/apikey/password dibuang. Untuk `speedtest`, `user:password@` dibuang dari `downloadUrl`, `uploadUrl`, `pingUrl`, dan `target`; URL dan host lainnya tetap disimpan agar bisa dijalankan ulang walau profil servernya sudah dihapus.
`target`: teks bebas untuk Recent Tasks (biasanya host).

### TaskEvent (`type` sebagai tag)

| type | field | arti |
|---|---|---|
| `started` | `taskId` | tugas mulai |
| `item` | `data` | satu hasil bertahap, bentuknya per alat (lihat bawah) |
| `progress` | `done`, `total`, `etaMs` (nullable) | progres (Port Scan, LAN Scan) |
| `log` | `message` | pesan info (mis. "ICMP ditolak, beralih ke TCP ping") |
| `output` | `data: number[]` | byte mentah dari server Telnet atau shell SSH |
| `hostKey` | `host, port, algorithm, fingerprint` (`SHA256:...`), `status: new/changed`, `knownFingerprint` (nullable, hanya `changed`) | SSH: host key belum dikenal atau berubah; koneksi menunggu `ssh_hostkey_reply` (batas 120 detik, lalu ditolak) |
| `connected` | `serverVersion` (nullable) | SSH: login berhasil, shell terbuka; SFTP sudah bisa dipakai |
| `finished` | `status: ok/cancelled/error`, `summary` (nullable), `error` (nullable) | tugas selesai |

### Parameter, item, dan ringkasan per alat

| Alat | params | item.data | summary |
|---|---|---|---|
| ping | `host, count (0 = terus), intervalMs, size, timeoutMs, mode: auto/icmp/tcp, tcpPort` | `seq, ip, method: icmp/tcp, ok, rttMs?, ttl?, bytes?, note?` (alasan gagal: timeout, unreachable) | `ip, method, sent, received, lossPct, minMs?, avgMs?, maxMs?, jitterMs?` |
| traceroute | `host, maxHops, timeoutMs, probes` | `ttl, ip?, hostname?, rttsMs: (number or null)[], reached` | `ip, hops, reached` |
| dns | `name, recordTypes: string[], resolver: system/cloudflare/google/<ip>` | `recordType, name, ttl, value` | `resolver, count, elapsedMs` |
| portscan | `host, ports ("22,80,8000-8100" atau preset web/mail/database/remote/common), timeoutMs, concurrency, grabBanner` | `port, state: open/closed/filtered, service?, banner?, rttMs?` (di atas 1024 port hanya port terbuka yang dikirim) | `ip, scanned, open, closed, filtered, openPorts, elapsedMs` |
| whois | `query` | `server, text` (satu per server yang ditanya) | `registrar?, created?, updated?, expires?, nameServers[], servers[]` |
| ipinfo | `query` (IP atau nama host; kosong = IP publik perangkat ini) | satu per alamat: `ip, version: 4/6, found, country?` (ISO 3166-1), `region?` (kode ISO 3166-2 tanpa negara, mis. `KS`), `city?, latitude?, longitude?, accuracyKm?, timeZone?, asn?, org?, hostname?` | `own, host?` (nama yang di-resolve), `local: { name, ip }[]` (IP LAN perangkat, hanya bila `own`) |
| telnet | `host, port, timeoutMs, cols, rows` | (tidak ada; pakai event `output`) | `bytesIn, bytesOut, durationMs` |
| ssh | `host, port (22), username, auth: { method: password/key/saved, password?, privateKey? (teks OpenSSH/PEM), passphrase?, credentialId? }, timeoutMs, cols, rows, keepaliveSec (0 = mati)` | (tidak ada; pakai event `output`) | `ip, port, username, authMethod, hostKeyFingerprint, serverVersion?, bytesIn, bytesOut, durationMs` |
| lanscan | `cidr? (kosong = otomatis), timeoutMs, concurrency, mdns` | `ip, hostname?, mac?, rttMs?, sources: string[], services: string[], isSelf` (upsert per `ip`: host yang sama bisa dikirim ulang saat nama, MAC, atau layanan mDNS diketahui) | `subnet, scanned, found, elapsedMs, interceptedPorts` (port yang dijawab perangkat di jalur atas nama semua alamat; alamat yang hanya menjawab di port itu tidak dihitung aktif maupun `scanned`) |
| wifi | `count (1 = sekali, 0 = terus sampai Stop), intervalSec` (jarak antar-awal scan; dinaikkan ke minimum platform: 5 detik di desktop, 30 detik di Android) | satu per putaran scan, lihat [Wi-Fi Analyzer](#wi-fi-analyzer) (Recent Tasks hanya menyimpan putaran terakhir) | `rounds, networks, connected: { ssid, band, channel, widthMhz } \| null, overlaps` (jaringan yang menimpa jaringan Anda dengan tingkat `high`/`medium`) |
| httpbench | `url, method, headers (satu "Nama: nilai" per baris), body, connections (1-64), durationSec (1-30), timeoutMs, insecure` - di luar batas ditolak dengan galat `invalid parameters` | satu per detik (yang terakhir bisa lebih pendek): `t, rps, requests, errors, p50Ms?, p99Ms?`; juga event `progress` (`done`/`total` dalam ms) | `url, ip, connections, durationMs, requests, rps, bodyBytes, bytesPerSec, latency: { avgMs, stdevMs, maxMs, p50Ms, p75Ms, p90Ms, p99Ms } \| null, statusCodes: { code, count }[], non2xx, errors: { connect, timeout, read, total }` |
| speedtest | `protocol: http/iperf3, server` (label profil), `downloadUrl, uploadUrl` (kosong = upload dilewati), `pingUrl` (kosong = ICMP ke host download, bila tidak bisa: waktu sambung TCP), `insecure` (http), `host, port` (iperf3, bawaan 5201), `ping, download, upload` (minimal satu), `streams` (1-16), `durationSec` (1-30 per arah), `maxMb` (batas data per arah dalam 10^6 byte, 0 = tanpa batas, maks 100000) - di luar batas ditolak dengan galat `invalid parameters` | ping: `phase: ping, seq, rttMs?` (satu per probe); download/upload tiap 250 ms: `phase: download/upload, t` (detik sejak fase mulai), `mbps` (250 ms terakhir), `bytes` (kumulatif per fase), `warmup` (sampel belum dihitung); juga event `progress` (`done`/`total` dalam ms untuk fase download dan upload) | `protocol, server, host, ip, ping: { method: http/icmp/tcp, sent, received, minMs?, avgMs?, maxMs?, jitterMs? } \| null, download, upload: { mbps? (null = tidak terukur), bytes, durationMs, streams, retransmits?, error? } \| null` (null = tidak dijalankan), `bytesTotal` |

### Wi-Fi Analyzer

Tujuannya melihat jaringan Wi-Fi mana yang saling tumpang tindih. Pemindaian bergantung platform (macOS CoreWLAN, Windows Native Wifi, Android `WifiManager` lewat plugin Kotlin `WifiScanPlugin`); semua hitungan sesudahnya ada di `crates/netkit/src/wifi/` dan diuji unit.

`item.data` (satu per putaran):

| field | isi |
|---|---|
| `round`, `at` | nomor putaran (mulai 1), waktu (ms epoch) |
| `stale` | Android menolak scan baru (batas 4 scan per 2 menit); data dari scan sebelumnya |
| `namesHidden` | sistem menyembunyikan nama dan BSSID (macOS tanpa izin Lokasi); analisis saluran tetap berlaku |
| `connection` | koneksi Wi-Fi perangkat ini, `null` bila tidak tersambung (tidak ada di riwayat sebelum 0.6.1): `id?` (`null` = tidak ada di hasil scan), `ssid?, bssid?, band?, channel?, widthMhz?, rssiDbm?, signal?, quality?` (`excellent`/`good`/`fair`/`poor`), `interferers?` |
| `networks` | `id, ssid?, bssid?, rssiDbm, band ("2.4"/"5"/"6"), channel (saluran utama), widthMhz, centerMhz, lowMhz, highMhz, security?, generation? (4-7), connected, missed, cochannel, overlapping` |
| `analysis` | `connectedId?, overlaps: { id, kind: cochannel/overlap, overlapMhz, severity: high/medium/low, sameSsid }[], channels: { band, channel, widthMhz, lowMhz, highMhz, aps, loadDbm?, dfs, current, best, bestDfs }[]` |

Aturan:
- `id` = BSSID (huruf kecil) bila ada; tanpa BSSID, `ssid@MHz` atau nomor urut. Jaringan yang tidak terlihat lagi tetap dikirim paling lama 3 putaran dengan `missed` 1-3 dan tidak ikut analisis.
- Saluran utama 2.4 GHz diambil dari DS Parameter Set (atau HT Operation) bila selisihnya paling banyak 4 dari frekuensi yang dilaporkan, karena beacon bisa tertangkap di saluran tetangga (Windows melaporkan frekuensi saat beacon diterima). Sinyal dibatasi ke -120..0 dBm.
- Lebar dan pusat kanal: nilai dari sistem bila ada (Android `channelWidth`/`centerFreq0`), lalu information element (HT Operation untuk 40 MHz di 2.4 GHz, VHT Operation untuk 80/160 MHz termasuk CCFS2 di HT Operation untuk AP extended NSS bandwidth, HE 6 GHz Operation, EHT Operation untuk 320 MHz; 80+80 MHz tampil sebagai segmen 80 MHz yang memuat saluran utama), lalu blok standar 802.11 untuk lebar yang dilaporkan, lalu 20 MHz. Rentang yang tidak memuat saluran utama atau keluar dari batas band dibuang. `lowMhz`/`highMhz` = pusat ± lebar/2.
- Nama lain dari radio yang sama (mis. jaringan tamu di router yang sama: rentang kanal sama, BSSID hanya beda di bit rendah atau bit locally administered, atau hanya beda di byte pertama bila salah satunya locally administered) tidak dihitung sebagai gangguan: tidak masuk `overlaps`, hitungan per jaringan, maupun beban saluran.
- Dua jaringan tumpang tindih bila rentangnya beririsan lebih dari 0 MHz di band yang sama. `cochannel`: saluran utama sama (saling mendengar dan bergiliran memakai udara); `overlap`: saluran utama berbeda tetapi spektrumnya beririsan (derau dan tabrakan, misalnya saluran 1 dan 3, atau kanal 80 MHz yang menimpa saluran 44). `severity` dari kuat sinyal jaringan lain: `high` >= -67 dBm, `medium` >= -80 dBm, selain itu `low`. `overlaps` dihitung terhadap jaringan yang tersambung, urut tingkat lalu sinyal. `cochannel`/`overlapping` per jaringan menghitung jaringan lain di putaran ini yang sinyalnya >= -80 dBm.
- Jaringan tersambung dicocokkan lewat BSSID, lalu nama dan saluran, lalu saluran dan sinyal terdekat (macOS tanpa izin Lokasi). Windows hanya memberi nomor saluran dan kualitas sinyal untuk link; keduanya dipakai bila BSSID link tidak ada di daftar (mis. alamat multi-link Wi-Fi 7).
- `connection.rssiDbm` = sinyal koneksi yang dilaporkan sistem, bukan hasil scan, karena scan Android bisa lama; nilai pengganti (-127 di Android, 0 di macOS) diabaikan dan diganti sinyal dari scan. Di Windows sinyal dari scan yang diutamakan, karena sinyal koneksinya hanya perkiraan dari persentase (paling tinggi -50 dBm).
- `connection.signal` menilai sinyal saja: `excellent` >= -55 dBm, `good` >= -67, `fair` >= -75, selain itu `poor`. `quality` = `signal`, turun satu tingkat bila `interferers` > 0. `interferers` = jumlah jaringan di `overlaps` yang sinyalnya lebih kuat dari koneksi ini atau kurang dari 10 dB di bawahnya; `null` bila jaringan tidak ada di hasil scan atau sinyalnya tidak diketahui. Yang dinilai sambungan ke router, bukan kecepatan internet.
- Rating saluran: 2.4 GHz selalu 20 MHz di saluran 1, 6, 11; 5 dan 6 GHz memakai lebar jaringan tersambung di band itu (paling lebar 160), atau 80 MHz. Kandidat 5 GHz mengikuti blok standar (80 MHz: 36, 52, 100, 116, 132, 149); 6 GHz 20 MHz memakai saluran PSC (5, 21, ...). Band hanya dinilai bila ada jaringan di sana atau Anda tersambung di sana. `loadDbm` = 10·log10 dari jumlah daya (mW) tiap jaringan lain yang beririsan, dikali porsi kanalnya yang jatuh di kandidat; `null` = kosong. Jaringan Anda sendiri tidak dihitung. `best` = kandidat non-DFS paling sepi (seri: lebih sedikit jaringan, lalu tetap di saluran sekarang); `bestDfs` = kandidat DFS yang lebih sepi dari `best`. Bila semua kandidat DFS (5 GHz 160 MHz), `best` = DFS yang paling sepi. DFS = 5 GHz saluran 52-144.

Galat diawali kode agar UI bisa memberi petunjuk dan tombol pengaturan: `location-permission:` (izin lokasi aplikasi ditolak; Android butuh lokasi presisi), `location-off:` (Lokasi mati; di Windows termasuk "Let desktop apps access your location"), `wifi-off:`, `no-adapter:`. Saat memantau, kegagalan satu putaran hanya dicatat di log; tiga kali berturut-turut menghentikan tugas.

```
invoke('wifi_open_settings', { page: 'location' | 'app' }) -> void
```

Desktop: keduanya membuka pengaturan privasi Lokasi (Windows `ms-settings:privacy-location`, macOS Privacy & Security > Location Services). Android: `location` membuka pengaturan Lokasi, `app` membuka info aplikasi (untuk izin yang sudah ditolak permanen). macOS meminta izin Lokasi (`CLLocationManager`) saat tugas `wifi` pertama dimulai; scan pertama itu masih tanpa nama, scan berikutnya setelah izin diberi menampilkan nama. Android meminta izin lokasi presisi saat scan pertama, bukan saat aplikasi dibuka. Lokasi perangkat tidak pernah dibaca; izin itu hanya membuka daftar Wi-Fi.

### IP Saya & Lokasi IP

Data dari `api.country.is` (GeoLite2, layanan yang sama dengan bendera negara), dipanggil dari Rust (`crates/netkit/src/ipinfo.rs`) dengan `?fields=city,subdivision,location,asn`. Permintaan hanya dikirim saat tugas dijalankan pengguna, dan tidak bergantung pada pengaturan `ipFlags`.

- **IP perangkat (`query` kosong):** satu permintaan lewat IPv4 dan satu lewat IPv6, karena server melaporkan alamat asal koneksi. Keluarga yang tidak bisa tersambung dianggap tidak ada di jaringan itu; galat lain (mis. 429) dicatat sebagai `log`. Tugas baru gagal bila keduanya gagal. Bila layanan tidak punya data untuk alamat itu (404), alamatnya dibaca dari `/cdn-cgi/trace` di host yang sama.
- **IP lain atau nama host:** nama di-resolve di perangkat, lalu paling banyak 8 alamat publik diperiksa. Hanya alamat publik yang dikirim (`is_public`, aturan yang sama dengan `isPublicIp` di `geo.ts`).
- `found: false` = layanan tidak punya data (mis. `1.1.1.1`). Tanpa wilayah dan kota, koordinat dan zona waktu dibuang karena hanya menunjuk titik tengah negara.
- `hostname` dari reverse DNS sistem (batas 2 detik); nama dengan karakter selain huruf, angka, `.`, `-`, `_` dibuang.
- Galat diawali kode: `not-public:` (alamat privat atau khusus; tidak ada yang dikirim), `rate-limited:` (HTTP 429).

## Data lokal

```
invoke('net_info') -> { interfaces: { name, ip, prefix, cidr }[], platform, capabilities: { icmp, arp, traceroute, httpbench, wifi } }
invoke('servers_list') -> Server[]
invoke('server_save', { server }) -> Server          // id kosong = baru
invoke('server_delete', { id }) -> void
invoke('servers_reorder', { ids: string[] }) -> void
invoke('servers_import', { servers: Server[] }) -> number
invoke('tasks_list', { limit, kind? }) -> TaskRow[]  // tanpa field result
invoke('task_get', { id }) -> TaskRow                // dengan result
invoke('task_delete', { id }) -> void
invoke('tasks_clear') -> void
invoke('settings_get') -> Record<string, string>
invoke('setting_set', { key, value }) -> void
```

`Server`: `id, name, host, port?, group, tags: string[], notes, sortOrder`.
`TaskRow`: `id, kind, target, params, status: running/ok/cancelled/error, startedAt (ms epoch), durationMs?, result?: { items: any[], summary, error, logs: string[], truncated: boolean, output? }`.

Kunci pengaturan: `theme` (system/light/dark), `locale` (id/en), `dnsResolver`, `customResolvers` (JSON array), `portscanConcurrency`, `lanscanConcurrency`, `retentionDays`, `retentionMax`, `acceptedTerms` (`1`), `ipFlags` (`1`/`0`, bawaan aktif), `autoUpdate` (`1`/`0`, bawaan aktif; hanya desktop), `speedtestServers` (JSON array profil Speed Test: `id, label, protocol: http/iperf3, downloadUrl, uploadUrl, pingUrl, insecure, host, port`; kosong secara bawaan, tidak ada server bawaan), `speedtestActive` (id profil yang dipilih).

## Bendera negara IP

Dijalankan di UI (`app/src/lib/geo.ts`), bukan di Rust: `GET https://api.country.is/<ip>`. Hanya IP publik yang dikirim; IP privat, loopback, link-local, CGNAT, dan multicast tidak pernah dikirim. Mati bila `ipFlags` = `0`.

## SSH dan SFTP

Satu koneksi SSH dipakai bersama oleh terminal dan SFTP: SFTP dibuka di atas tugas `ssh` yang sedang berjalan (`taskId`) setelah event `connected`, jadi login dan konfirmasi host key cukup sekali. Saat tugas berakhir, semua operasi SFTP-nya ikut dibatalkan.

**Rahasia tidak pernah disimpan di SQLite.** Sebelum masuk Recent Tasks, `params.auth` disederhanakan menjadi `{ method, credentialId? }`; `password`, `privateKey`, dan `passphrase` dibuang. Keluaran terminal SSH juga tidak disimpan (bisa memuat token atau isi berkas rahasia), jadi `result.output` hanya ada untuk Telnet. Rahasia yang disimpan pengguna ada di keychain OS (Keychain di macOS/iOS, Credential Manager di Windows, Keystore di Android) di bawah layanan `id.go.tabalongkab.nettools.ssh`, akun = `credentialId`. SQLite hanya menyimpan metadatanya.

### Host key

```
invoke('ssh_hostkey_reply', { taskId, fingerprint, accept: boolean, remember: boolean }) -> void   // fingerprint = yang ditampilkan; jawaban untuk kunci lain ditolak
invoke('known_hosts_list') -> KnownHost[]
invoke('known_host_delete', { id }) -> void
```

`KnownHost`: `id, host, port, algorithm, fingerprint, addedAt (ms epoch)`. Host key yang cocok dengan yang tersimpan diterima tanpa bertanya. Host key berbeda dari yang tersimpan selalu memunculkan `hostKey` dengan `status: changed`; `remember` lalu mengganti yang lama.

### Kredensial tersimpan

```
invoke('keychain_available') -> boolean               // false: UI menyembunyikan "simpan kredensial"
invoke('ssh_credentials_list') -> SshCredential[]
invoke('ssh_credential_save', { credential, secret }) -> SshCredential   // id kosong = baru; secret null = rahasia lama tetap
invoke('ssh_credential_delete', { id }) -> void      // hapus metadata dan rahasia di keychain
```

`SshCredential`: `id, label, username, kind: password/key, keyType? (mis. "ssh-ed25519"), keyFingerprint?, createdAt`.
`secret`: `{ password }` untuk `kind: password`, `{ privateKey, passphrase? }` untuk `kind: key`. Kunci divalidasi saat disimpan (dibuka dengan passphrase-nya); `keyType`/`keyFingerprint` diambil dari kunci itu.
`Server` mendapat field opsional `sshUser?` dan `sshCredentialId?` untuk membuka SSH langsung dari Daftar Server.

### SFTP

```
invoke('sftp_home', { taskId }) -> string                                   // direktori awal (realpath ".")
invoke('sftp_list', { taskId, path }) -> SftpEntry[]
invoke('sftp_mkdir', { taskId, path }) -> void
invoke('sftp_rename', { taskId, from, to }) -> void
invoke('sftp_remove', { taskId, path, isDir }) -> void                       // direktori harus kosong
invoke('sftp_download', { taskId, remotePath, localPath, onProgress: Channel<Transfer> }) -> string   // transferId
invoke('sftp_upload', { taskId, localPath, remotePath, onProgress: Channel<Transfer> }) -> string
invoke('sftp_cancel', { transferId }) -> void
```

`SftpEntry`: `name, path, kind: file/dir/symlink/other, size, modified (ms epoch, nullable), permissions (mis. "rwxr-xr-x")`. Urutan: direktori dulu, lalu nama.
`Transfer` (event `type`): `progress { transferId, done, total }` (paling sering tiap 100 ms), `finished { transferId, status: ok/cancelled/error, error? }`.
`localPath` berasal dari dialog simpan/buka; di Android dan iOS bisa berupa URI konten, yang dibuka lewat plugin fs.

## Asisten AI (BYOK)

Opsional dan mati secara bawaan (`settings.aiEnabled`). Permintaan dikirim **dari Rust** (reqwest, rustls + ring, akar sertifikat Mozilla bawaan), bukan dari webview: kunci API tidak pernah sampai ke JavaScript, CSP tetap tertutup, dan server lokal lewat http (Ollama, LM Studio) tetap bisa dipakai di Android dan iOS. Tidak ada server NetTools di antaranya.

```
invoke('ai_key_set', { providerId, key, baseUrl, allowHttp? }) -> void   // key kosong = hapus; kunci terikat ke origin baseUrl
invoke('ai_key_delete', { providerId }) -> void
invoke('ai_key_has', { providerId, baseUrl }) -> boolean     // true hanya bila kunci disimpan untuk origin yang sama
invoke('ai_models', { provider }) -> string[]              // sekaligus uji koneksi
invoke('ai_chat', { provider, system, messages, tools?, onEvent: Channel<AiEvent> }) -> string   // requestId
invoke('ai_cancel', { requestId }) -> void
```

`provider`: `{ id, kind: openai/anthropic/gemini, baseUrl, model, allowHttp }`. Profil lengkap (`AiProvider`, ditambah `label`) disimpan UI di pengaturan `aiProviders` (JSON); `aiActive` = id yang dipakai; `aiConsent` = id penyedia yang sudah disetujui pengguna untuk menerima data (diminta sekali per penyedia, dan diminta lagi bila host base URL berubah).
`messages`: `{ role: user/assistant/tool, content, toolCalls?, toolCallId?, name? }[]`, paling banyak 400 pesan dan 400.000 karakter termasuk `system`. Backend menormalkan urutan: pesan assistant di awal dibuang, pesan kosong dilewati, dan pesan berurutan dengan peran sama digabung (Anthropic/Gemini menolak urutan lain).
`AiEvent` (`type`): `delta { text }`, `toolCall { call }`, `done { stopReason }` (`cancelled` bila dibatalkan), `error { message }`. Tepat satu `done` atau `error` di akhir; `toolCall` selalu datang sebelum `done`.
`tools`: `{ name, description, parameters (JSON Schema) }[]`, paling banyak 8. `ToolCall`: `{ id, name, arguments, signature? }`; `signature` (thought signature Gemini) harus dikirim balik apa adanya di `toolCalls` pesan assistant. Hasil tool dikirim sebagai pesan `{ role: tool, toolCallId, name, content }`. Backend memetakan ke format tiap penyedia: OpenAI `tool_calls`/`role: tool`, Anthropic blok `tool_use`/`tool_result`, Gemini `functionCall`/`functionResponse`.

| kind | endpoint | autentikasi |
|---|---|---|
| `openai` | `POST {baseUrl}/chat/completions` (`stream: true`), `GET {baseUrl}/models` | `Authorization: Bearer` (dilewati bila kunci kosong, untuk Ollama/LM Studio) |
| `anthropic` | `POST {baseUrl}/messages` (`max_tokens` 4096), `GET {baseUrl}/models` | `x-api-key`, `anthropic-version: 2023-06-01` |
| `gemini` | `POST {baseUrl}/models/{model}:streamGenerateContent?alt=sse`, `GET {baseUrl}/models` | `x-goog-api-key` (header, tidak di URL) |

Aturan:
- `baseUrl` wajib `https`; `http` hanya bila host (IP atau nama yang di-resolve tepat sebelum permintaan) adalah loopback, IP privat/link-local, atau 100.64.0.0/10 (Tailscale), atau bila pengguna mencentang **Izinkan http ke alamat ini** (`allowHttp`) untuk server internal di rentang lain (mis. 30.0.0.0/8). Opsi itu hanya melonggarkan aturan skema: kunci tetap terikat ke origin `http://host:port` tempat ia disimpan. URL dengan `user:pass@` ditolak. Redirect tidak diikuti. Jawaban 200 yang bukan `text/event-stream` dianggap galat.
- Kunci API disimpan di keychain OS di bawah layanan `id.go.tabalongkab.nettools.ai`, akun = `providerId`, nilai = JSON `{ key, origin }`. Kunci hanya dikirim ke origin tempat ia dimasukkan; bila `baseUrl` berubah, permintaan ditolak sampai kunci dimasukkan lagi (UI menghapus kunci lama saat host berubah). Tanpa keychain (Linux), kunci hanya di memori sampai aplikasi ditutup. Kunci disensor (`***`) dari setiap pesan galat.
- Batas waktu: sambung 15 detik, jeda antar-baca 120 detik; jawaban dipotong di 400.000 karakter.
- Riwayat obrolan hanya di memori (tidak ditulis ke SQLite) dan hilang saat sesi SSH berakhir atau aplikasi ditutup.
- Perintah dari AI tidak pernah dijalankan otomatis: tombol **Sisipkan** membersihkan karakter kontrol (CR jadi LF, tab jadi spasi, sisanya dibuang), lalu mengetik perintah lewat paste xterm tanpa Enter. Blok multi-baris hanya disisipkan bila shell memakai bracketed paste; tanpa itu perintah disalin ke papan klip. Blok multi-baris dan perintah yang cocok dengan pola berisiko (`rm -rf`, `mkfs`, `dd of=`, `shutdown`, flush firewall, dll.) meminta konfirmasi dulu. Keluaran terminal dan teks terpilih hanya ikut satu pertanyaan, lalu harus dipilih lagi.

### Asisten SSH yang menjalankan perintah

Di sesi SSH yang tersambung, asisten AI memakai tool `run_command { command, reason }`. Ada dua cara menjalankannya, dipilih di panel AI (pengaturan `aiSshMode`):

**Terminal (bawaan, `terminal`).** Perintah diketik ke terminal pengguna seperti orang mengetik: terlihat, di shell interaktif yang sama (cd, variabel, `su`/`sudo -i` ikut), dan password sudo diketik sendiri oleh pengguna. Logikanya ada di `app/src/lib/termAgent.ts`, tanpa perintah backend baru (memakai `task_input`):
- Sekali per shell, bila prompt tampak seperti shell (`$ `, `# `, `% `), app mengetik satu baris hook (diawali spasi agar tidak masuk riwayat bash). Di bash hook ini ditambahkan ke `PROMPT_COMMAND`, di zsh ke `precmd_functions`. Hook mencetak penanda tak terlihat `ESC ] 6973 ; <nonce> ; D ; <exit> BEL` sebelum setiap prompt. `nonce` acak per sesi, jadi penanda tiruan yang dicetak program di server diabaikan. Kode bash/zsh dijalankan lewat `eval` agar sh/dash/ash hanya mem-parsing string dan menjawab `ESC ] 6973 ; <nonce> ; N BEL` (tanpa hook). Aman untuk `set -u`. Baris hook disembunyikan dari layar dan diganti satu baris keterangan. Hook hanya berlaku di sesi itu dan tidak menyentuh berkas apa pun.
- Semua keluaran melewati filter sebelum sampai ke xterm: penanda dibuang, lalu yang dicetak perintah AI (setelah gema baris perintahnya) dikumpulkan, paling banyak 64 KB.
- AI hanya mengetik saat terminal siap: ada prompt, tidak ada program layar penuh (alternate screen), dan pengguna tidak mengetik apa pun sejak Enter/Ctrl-J/Ctrl-C terakhir (Ctrl-O, Ctrl-D, dan Enter pada baris yang memuat `!` atau diawali `^` tidak dihitung mengosongkan baris, karena baris bisa terisi lagi dari history) (setiap tombol dilacak, bukan dibaca dari layar; prompt baru tidak menghapus status ini karena ketikan saat perintah berjalan muncul lagi di prompt berikutnya; balasan otomatis xterm tidak dihitung). Selama menunggu, kartu menampilkan "Menunggu terminal siap". Setelah 25 detik, model menerima galat berisi alasannya (teks di baris perintah, program layar penuh, atau perintah belum selesai). Baris yang tenang tetapi tidak dikenali sebagai prompt (dan bukan pertanyaan seperti password atau `[y/n]`) dianggap "belum pasti": hook tidak dipasang di sana, dan setiap perintah minta persetujuan dengan peringatan di kartunya. Perintah dikirim sebagai bracketed paste bila shell memintanya.
- Perintah selesai saat penanda datang (dengan exit code). Tanpa hook (mode dasar, mis. sh, MikroTik, Cisco), perintah dianggap selesai saat prompt yang sama muncul lagi dan keluaran sudah tenang, tanpa exit code. Bila hook hilang (mis. setelah `sudo -i`), app beralih ke deteksi prompt lalu memasang hook lagi di shell baru. Mode dasar yang diputuskan di satu prompt (mis. `mysql>`) dicoba lagi saat prompt shell lain muncul, paling banyak 3 percobaan gagal per sesi.
- Hanya satu baris per panggilan, tanpa karakter kontrol. Perintah yang memuat `!` di mana pun atau diawali `^` ditolak, karena history expansion bash/zsh akan mengubahnya sebelum dijalankan sehingga yang berjalan bisa berbeda dari yang diperiksa dan ditampilkan. Pager yang terbuka ditutup dengan `q`. Batas waktu 30 detik untuk perintah hanya-baca dan 120 detik untuk perintah yang disetujui, diperpanjang selama perintah menunggu input seperti password (paling lama 10 menit). Perintah hanya-baca yang melewati batas waktu atau terkena Stop dihentikan dengan `q` lalu Ctrl-C (dua tulisan terpisah). Perintah yang disetujui **tidak** dihentikan (mis. `apt upgrade` yang terputus bisa merusak paket): perintah tetap berjalan di terminal, model menerima keluaran sejauh itu, dan perintah berikutnya menunggu prompt kembali.
- Perintah hanya-baca jalan otomatis hanya bila hook aktif (bash/zsh) dan prompt yang tampil berasal dari shell itu; kondisi ini dicek lagi tepat sebelum mengetik. Di mode dasar semua perintah minta persetujuan, karena daftar izin hanya berlaku untuk shell POSIX.

**Terpisah (`exec`).** Perintah dijalankan di channel exec terpisah pada koneksi yang sama dan tidak tampil di terminal:

```
invoke('ssh_exec', { taskId, execId, command, timeoutMs? }) -> ExecOutput   // channel exec terpisah, tanpa PTY
invoke('ssh_exec_cancel', { execId }) -> void
```

`ExecOutput`: `stdout, stderr` (masing-masing paling banyak 64 KB), `exitCode` (nullable), `signal` (nullable), `timedOut, cancelled, truncated, durationMs`. Batas waktu bawaan 30 detik (maksimum 300). Saat batas waktu atau dibatalkan, app mengirim sinyal `KILL` (bila server mendukung) lalu menutup channel; model diberi tahu perintah mungkin masih berjalan. Server yang menolak exec (mis. perangkat jaringan) menghasilkan galat yang jelas. Stdin perintah langsung ditutup (EOF), jadi program yang menunggu input (mis. pertanyaan berkas konfigurasi dpkg) langsung mendapat akhir input alih-alih menggantung sampai batas waktu. Perintah berjalan di channel sendiri pada koneksi yang sama, jadi terminal pengguna tidak terganggu; tiap perintah memakai shell baru.

Untuk kedua cara, persetujuan diputuskan UI (`isReadOnly` di `app/src/lib/ai.ts`). Yang langsung dijalankan hanya perintah dari daftar izin yang tidak bisa mengubah host, menjalankan program lain, atau mengirim data ke mana pun: pembaca murni (mis. `ls`, `cat`, `df`, `ps`, `grep`) dan perintah dengan argumen yang diperiksa (mis. `ss` tanpa `-K`, `ip ... show`, `systemctl status`, `journalctl` tanpa `-f`/`--vacuum`, `docker ps`, `iptables -L`), juga bila disambung pipe. Perintah dicocokkan dengan nama saja, tidak pernah lewat path. Selain itu menunggu tombol **Jalankan**/**Tolak**: `;`, `&&`, `||`, `&`, substitusi, backslash, redirect (kecuali `2>/dev/null` dan `2>&1`), awalan variabel, glob/variabel pada perintah yang argumennya diperiksa, dan **semua perintah yang membuka koneksi jaringan** (`ping`, `curl`, `dig`, `nc`, dll.), karena keluaran server bisa menyetir model untuk mengirim data ke host lain. Perintah yang cocok dengan pola berisiko diberi peringatan. Setiap panggilan tool selalu dijawab (hasil, ditolak, atau dibatalkan) agar riwayat tetap valid. Satu pertanyaan paling banyak 15 putaran model; Stop membatalkan stream, persetujuan yang menunggu, dan perintah yang sedang berjalan. Keluaran yang dikirim ke model dipotong ke 6.000 karakter terakhir per aliran.

### Asisten DevOps (layar Asisten AI)

Di layar Asisten AI, model mengelola Daftar Server dan menjalankan perintah lewat SSH di server tersimpan, satu atau banyak sekaligus (mis. "cek update apt di semua server grup proxmox"). Logikanya ada di `app/src/lib/devops.ts`; setiap panggilan tool tampil sebagai kartu.

| Tool | Isi | Persetujuan |
|---|---|---|
| `list_servers { group?, query? }` | Server (id, nama, host, port, grup, tag, login SSH, catatan), daftar grup, dan label kredensial SSH tersimpan | Tidak (data lokal) |
| `add_server { name, host, port?, group?, tags?, notes?, sshUser?, credential? }` | Menambah server; `credential` = label kredensial tersimpan | Ya |
| `update_server { server, ...field }` | Mengubah field yang diberikan saja; string kosong dan `port: 0` menghapus nilai | Ya |
| `remove_server { server }` | Menghapus server (kredensialnya tetap) | Ya |
| `run_on_servers { command, reason?, servers?, group?, tag?, all?, timeoutSec? }` | Satu perintah di banyak server; semua filter yang diberikan harus cocok | Perintah hanya-baca tidak; lainnya satu persetujuan untuk seluruh batch |

`server` = id, nama persis, atau host. Nama yang tidak ditemukan atau cocok dengan lebih dari satu server ditolak sebelum apa pun dijalankan. Model tidak pernah melihat atau membuat password dan private key: kredensial disimpan pengguna di alat SSH, dan model hanya menunjuknya lewat label.

Setiap panggilan dihitung ulang dari argumennya sendiri terhadap Daftar Server dan kredensial terbaru tepat sebelum persetujuan (tidak pernah dicari lewat id panggilan, yang dipilih penyedia), jadi kartu yang disetujui sama dengan yang dijalankan, dan panggilan boleh merujuk server yang ditambahkan panggilan sebelumnya di jawaban yang sama. Backend juga memberi id baru pada panggilan tool yang id-nya kosong atau berulang dalam satu jawaban. Tambah atau ubah server yang membuat kredensial tersimpan dipakai untuk login ke tujuan baru (host, port, pengguna, atau kredensial berubah) menampilkan peringatan `pengguna@host:port` di kartu; perubahan pada server yang sudah punya login ditandai berisiko. Kartu perintah menampilkan login tiap server. Perintah yang memuat karakter tak terlihat atau kontrol (zero-width, bidi, CR, C0/C1 selain tab dan baris baru) ditolak, juga untuk `run_command` di sesi SSH. Hasil `list_servers` (termasuk catatan server, dipotong 200 karakter) dan keluaran perintah dikirim ke penyedia AI yang sudah disetujui pengguna, sama seperti konteks lain.

```
invoke('server_exec', { serverId, execId, command, expected: { host, port, sshUser, credentialId }, timeoutMs?, onEvent: Channel<TaskEvent> }) -> ExecOutput
invoke('ssh_exec_cancel', { execId }) -> void        // juga menghentikan server_exec
invoke('ssh_hostkey_reply', { taskId: execId, fingerprint, accept, remember }) -> void
```

`server_exec` membaca server dari SQLite dan menolak bila host, port, pengguna SSH, atau kredensialnya berbeda dari `expected` (login yang tampil saat disetujui). Lalu kredensial dibaca dari keychain, login (pengguna = `sshUser` server atau pengguna kredensial; port = `port` server atau 22; sambung TCP 10 detik, seluruh login termasuk banner, pertukaran kunci, pertanyaan host key, dan autentikasi paling lama 10 + 120 + 30 detik), menjalankan perintah di channel tanpa PTY, lalu memutus koneksi. Server tanpa `sshCredentialId` ditolak dan di kartu tampil "dilewati". Host key mengikuti aturan SSH: kunci yang belum dikenal atau berubah dikirim sebagai event `hostKey` di `onEvent`, ditampilkan satu per satu dengan dialog host key yang sama, dan dijawab dengan `execId` sebagai `taskId`. Pertanyaan yang datang setelah perintahnya selesai atau dihentikan diabaikan; dialog membawa fingerprint yang ditampilkannya, dan tombol terima baru aktif 600 ms setelah kunci tampil, agar klik untuk pertanyaan sebelumnya tidak menerima kunci lain. Batas waktu perintah bawaan 60 detik dari backend (maksimum 3.600); UI memakai 30 detik untuk perintah hanya-baca dan 1.800 detik untuk yang disetujui, kecuali model memberi `timeoutSec`. Saat batas waktu atau Stop, app mengirim `KILL` lalu menutup channel; model diberi tahu bahwa operasi paket mungkin berhenti di tengah (`dpkg --audit`, `dpkg --configure -a`). Perintah yang berakhir tanpa status keluar dihitung gagal. Paling banyak 4 server berjalan bersamaan dan 50 server per panggilan. Keluaran yang dikirim ke model berbagi jatah 12.000 karakter untuk satu batch (paling sedikit 600 karakter terakhir per aliran per server). Keluaran tidak disimpan ke Recent Tasks.

## Speed Test

Mengukur ping, download, dan upload ke server yang dikelola pengguna sendiri; tidak ada server bawaan dan tidak ada data yang dikirim ke pihak lain. Jalan di desktop, iOS, dan Android. Logikanya di `crates/netkit/src/speedtest/`. Urutannya ping, download, upload. Fase yang gagal tidak menghentikan fase lain (galatnya ada di `error` fase itu); tugas baru berstatus `error` bila tidak ada satu fase pun yang terukur.

**HTTP** (LibreSpeed atau URL sendiri). Profil LibreSpeed di UI mengisi `<base>/backend/garbage.php?ckSize=100` (download) dan `<base>/backend/empty.php` (upload dan ping).
- Ping: satu permintaan pemanasan lalu 10 GET berturut-turut ke `pingUrl` di satu koneksi keep-alive; waktu dihitung sampai body habis dibaca. Tanpa `pingUrl`: 10 ICMP echo ke host download (jeda 200 ms), atau waktu sambung TCP ke port URL bila ICMP tidak tersedia.
- Download: `streams` koneksi keep-alive, masing-masing GET berulang ke `downloadUrl`; hanya body jawaban 2xx yang dihitung, saat diterima. Jawaban di bawah 256 KiB ditolak (bukan berkas uji). Sebuah permintaan dianggap berhasil begitu jawaban 2xx sudah mengirim 256 KiB, walau belum selesai; fase (download maupun upload) yang bergalat tanpa satu pun permintaan berhasil tidak punya `mbps`. 1,5 detik pertama (paling banyak seperempat durasi) tidak dihitung.
- Upload: POST byte acak (`Content-Type: application/octet-stream`) berulang ke `uploadUrl`; byte dihitung saat diserahkan ke koneksi. Body mulai 1.000.000 byte (di bawah `client_max_body_size` bawaan nginx) dan berlipat dua selama permintaan selesai di bawah 1 detik, paling besar 32 MiB. Bila server menolak body besar (413 atau koneksi diputus), ukuran diturunkan lagi; 413 pada 1 MB, atau koneksi yang terus diputus server pada ukuran itu, menjadi galat yang menyebut `client_max_body_size`/`LimitRequestBody`. 2 detik pertama (paling banyak seperempat durasi) tidak dihitung.
- URL yang memuat `user:password@` ditolak (`InvalidParams`); Speed Test tidak mengirim autentikasi.
- Header: `User-Agent: TabalongNetTools-SpeedTest`, `Accept-Encoding: identity`, `Cache-Control: no-cache`. Redirect tidak diikuti (galat menyebut `Location`). Batas waktu sambung 10 detik. Batas jeda 10 detik tanpa kemajuan (selama upload dihitung sejak potongan body terakhir diserahkan ke koneksi, bukan lama seluruh body). Koneksi yang gagal 3 kali berturut-turut berhenti.

**iperf3** (TCP, kompatibel dengan `iperf3 -s` dari esnet). Download memakai mode reverse (server mengirim), upload mode normal; tiap arah satu sesi, berurutan dengan jeda 500 ms karena server iperf3 hanya melayani satu uji sekaligus. Alurnya mengikuti `iperf_client_api.c`: cookie 37 byte, `PARAM_EXCHANGE` (JSON `tcp, omit: 0, time, num: 0, blockcount: 0, parallel, len: 131072, reverse?, client_version`, diawali panjang 4 byte big-endian), `CREATE_STREAMS`, `TEST_START`, `TEST_RUNNING`, lalu klien mengirim `TEST_END`, `EXCHANGE_RESULTS` (id stream 1, 3, 4, ...), `DISPLAY_RESULTS`, `IPERF_DONE`. Hasil download dari byte yang diterima klien; hasil upload dari byte yang diterima server (seperti baris "receiver" di CLI iperf3). `retransmits` diisi dari laporan server bila server pengirimnya (download di server Linux). Tanpa pemanasan (`omit: 0`), sama dengan bawaan CLI. Ping memakai ICMP; bila ICMP tidak tersedia atau tidak dijawab, ping diambil dari waktu sambung TCP koneksi kontrol dan data iperf3 (tanpa koneksi tambahan ke server). `ACCESS_DENIED`, atau koneksi kontrol yang ditutup/di-reset sebelum state pertama, tampil sebagai "server sedang dipakai" (server sibuk menutup tanpa membaca cookie, sehingga jawabannya bisa hilang). `SERVER_ERROR` tampil dengan kodenya, juga bila dikirim sebagai ganti JSON hasil. Dibatalkan: klien mengirim `CLIENT_TERMINATE`. UDP, `--bidir`, dan autentikasi RSA tidak didukung.

Hasil per fase dihitung dari byte setelah pemanasan dibagi waktunya, dalam megabit per detik (10^6). Fase berhenti saat durasi habis, batas data tercapai, semua stream berhenti, atau dibatalkan. Batas data dicek pada setiap potongan data (bukan per sampel 250 ms), jadi kelebihannya hanya sebesar data yang sedang di jalan (kira-kira satu buffer per stream).
