# Hardware — placas da bancada

> Preenchido no bring-up de cada placa (issues com label `board`). O que estiver marcado
> "datasheet" ainda não foi conferido na placa. A porta COM de cada placa **não** entra aqui:
> muda de PC para PC.

## Inventário

| Chip | Placa (modelo exato) | Núcleo | Rádios (datasheet) | USB-Serial/JTAG | Portas na placa | Flash / PSRAM | Revisão | Conferido em |
|------|----------------------|--------|--------------------|-----------------|-----------------|---------------|---------|--------------|
| ESP32 | ESP32 DevKit V1, chip ESP32-D0WD-V3 (pacote 1) | Xtensa LX6 ×2 | Wi-Fi 4, BT clássico + BLE | não (JTAG só com sonda externa, GPIO12–15) | 1 UART via CH9102 (`1A86:55D4`) | 4 MB externa (JEDEC `5E` `4016`), sem PSRAM (D0WD) | v3.1 | 2026-11-26 (parte 1) · 2026-11-28 (parte 2) |
| ESP32-C3 | DevKit ESP32-C3 (modelo exato a confirmar), chip ESP32-C3 QFN32 com flash embutida (eFuse: 4 MB, XMC, 105 °C → provável ESP32-C3FH4) | RISC-V ×1 | Wi-Fi 4, BLE 5 | sim | UART via CH340K (`1A86:7522`) + USB nativo (`303A:1001`); há **duas** C3 na bancada (ver resultados) | 4 MB embutida (JEDEC `46` `4016`), sem PSRAM | v0.4 | 2026-11-26 (parte 1) · 2026-11-28 (parte 2) |
| ESP32-C5 | Duas placas C5 iguais (modelo exato a confirmar; o firmware de fábrica imprime `ESP32-C5-340X`), chip ESP32-C5 com flash embutida (eFuse: 4 MB, XMC; `TEMP` = 1, `PSRAM_CAP` = 0 → ESP32-C5HF4 pela nomenclatura do esptool `master`) | RISC-V HP + LP | Wi-Fi 6 2,4/5 GHz, BLE 5, 802.15.4 | sim | UART via CH340 (`1A86:7523`) + USB nativo (`303A:1001`) | 4 MB embutida (JEDEC `46` `4016`), sem PSRAM no encapsulamento | v1.0 | 2026-12-02 (partes 1 e 2) |
| ESP32-C6 | DevKit ESP32-C6 (modelo exato a confirmar), chip ESP32-C6 QFN40 sem flash embutida | RISC-V HP + LP | Wi-Fi 6 2,4 GHz, BLE 5, 802.15.4 | sim | UART via CH343 (`1A86:55D3`) + USB nativo (`303A:1001`) | 16 MB externa (JEDEC `68` `4018`), sem PSRAM | v0.2 | 2026-11-26 (parte 1) · 2026-11-27 (parte 2) |
| ESP32-S3 | DevKit ESP32-S3 (modelo exato a confirmar), chip ESP32-S3 QFN56 com PSRAM embutida (eFuse: 8 MB, AP 3,3 V, 85 °C → provável ESP32-S3R8) | Xtensa LX7 ×2 | Wi-Fi 4, BLE 5 | sim (+ USB OTG) | UART via CH343 (`1A86:55D3`) + USB nativo; com o firmware de demonstração a USB aparece como OTG (`303A:4001`) | 16 MB externa quad 3,3 V (JEDEC `68` `4018`), PSRAM 8 MB embutida | v0.2 | 2026-11-26 (parte 1) · 2026-11-27 (parte 2) |
| ESP32-P4 | Duas placas Wireless-Tag WT9932P4-TINY (nome dado pelo app de fábrica `wt_factory_esp32p4`; confirmar na serigrafia), chip ESP32-P4 pacote 0 | RISC-V ×2 (HP) + LP | nenhum no chip (DevKits usam um coprocessador de rádio) | sim (+ USB OTG HS) | só USB nativo (`303A:1001`), sem ponte USB-UART; com o app de fábrica a USB vira OTG (`303A:4001`) | 16 MB externa (JEDEC `46` `4018`), PSRAM no encapsulamento: 32 MB AP pelo app de fábrica (o eFuse só diz "presente") | v3.2 | 2026-12-04 (partes 1 e 2) |
| ESP32-H2 | Duas placas H2 (modelo exato a confirmar), chip ESP32-H2 com flash embutida (eFuse: `FLASH_CAP` = 1 → 4 MB, `FLASH_VENDOR` = 2 → GD, `TEMP` = 1 → ESP32-H2FH4 pela nomenclatura do esptool `master`; a v1.2 deve ser a variante "S", ESP32-H2FH4S) | RISC-V ×1 | BLE 5, 802.15.4 (sem Wi-Fi) | sim | UART via CH343 (`1A86:55D3`) + USB nativo (`303A:1001`) | 4 MB embutida (JEDEC `C8` `4016`), sem PSRAM | v0.1 e v1.2 | 2026-12-06 (partes 1 e 2) |

Referências de cada placa (chip, eFuses, flash): `host/tests/fixtures/<chip>.json`, com a versão
do esptool e os comandos exatos. Fontes: [ESP32 Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32_datasheet_en.pdf),
[ESP32-C3 Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c3_datasheet_en.pdf),
[ESP32-C5 Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c5_datasheet_en.pdf),
[ESP32-C6 Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c6_datasheet_en.pdf),
[ESP32-S3 Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s3_datasheet_en.pdf),
[ESP32-P4 Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-p4_datasheet_en.pdf),
[ESP32-H2 Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-h2_datasheet_en.pdf)
(variantes e nomenclatura de pacote/flash).

Tudo nas colunas "datasheet" deve ser confirmado contra o datasheet/TRM de cada chip ao
preencher a linha (citar a fonte na issue de bring-up).

## Identificação das portas (VID:PID)

| VID:PID | O que é | Observação |
|---------|---------|------------|
| `303A:1001` | USB-Serial/JTAG nativo da Espressif | serial + JTAG na mesma porta; reset faz a porta sumir e voltar. No Windows a COM se chama "Dispositivo Serial USB" (driver `usbser`), interface `MI_00`; o JTAG é `MI_02` (WinUSB). O número de série (= MAC base, `AA:BB:CC:DD:EE:FF`, maiúsculas com `:`) está no **dispositivo composto pai**, não na COM — conferido na C6; o `serialport` 4.10.1 o entrega (sobe até o pai) com `interface = 0` |
| `10C4:EA60` | Silicon Labs CP210x | ponte USB-UART comum em DevKitC |
| `1A86:7523` | WCH CH340 | placas C5 da bancada (driver `CH341SER`); **sem número de série USB** |
| `1A86:7522` | WCH CH340K | placa C3 da bancada (driver `CH341SER`); **sem número de série USB**: o ID do Windows é a posição no hub |
| `1A86:55D3` / `1A86:55D4` | WCH CH343 / CH9102 | `55D3` = CH343 nas placas C6, S3 e H2, `55D4` = CH9102 na placa ESP32 (as duas com driver `CH343SER`); **as duas têm número de série USB**, que identifica a ponte, não o chip (ADR-008) |
| `0403:6010` | FTDI FT2232 | ESP-Prog: um canal JTAG + um canal UART |

Conferir cada linha com o Gerenciador de Dispositivos ao fazer o bring-up.

## Resultados da bancada (parte 2 do bring-up, issue #59)

O `devkit-tester` rodado em cada placa e comparado com a referência da parte 1 (`esptool`
v4.12.dev1, fixtures em `host/tests/fixtures/`). Windows 11, host da `main` de 2026-11-27/28. Em
todas: chip e revisão iguais aos do `esptool chip_id` (critério 1 do PRD), ficha (aba Board)
conferida e a placa de volta ao firmware dela no fim (`✓ board back to its app`). A placa sai
como entrou: prova de hash da flash na seção seguinte.

### ESP32 — DevKit V1 (`1c:c3:ab:d2:25:b4`), issue #26
- **Portas:** só a ponte CH9102 (`1A86:55D4`); o chip não tem USB nativa.
- **Resultado:** 10 passed, 1 skipped (`usb-serial-jtag`: "chip has no USB-Serial/JTAG; JTAG needs
  an external probe (GPIO12-15)", critério 2).
- **Lido:** ESP32-D0WD-V3 v3.1, pacote 1, cristal 40 MHz, flash `0x5E4016` 4 MB externa, sem PSRAM;
  identidade pelo registrador mágico `0x40001000 = 0x00F01D83` em 3 ms (o host não pergunta
  `GET_SECURITY_INFO`, que este ROM não tem).
- **Armadilhas:** o `uart-bridge` leva ~6,4 s (o `detect_chip` do espflash ainda espera ~3 s pelo
  `GET_SECURITY_INFO`, e o auto-reset do DevKit V1 pede algumas tentativas); logo depois de plugar,
  a identificação pode dar timeout — o host tenta duas vezes (#58).

### ESP32-C3 — bring-up (`80:53:e0:0a:5d:70`), issue #27
- **Portas:** ponte CH340K (COM10); a USB nativa desta placa tem **mau contato** (conecta e
  desconecta sozinha) e ficou desligada.
- **Resultado (2026-11-28, `--no-tui --port COM10`):** 10 passed, 1 skipped (`usb-serial-jtag`:
  "native USB not connected on this board").
- **Lido:** v0.4, pacote 0, cristal 40 MHz, flash embutida 4 MB XMC (`0x464016`), sem PSRAM — igual
  à parte 1. Flash praticamente vazia (24 bytes ≠ `0xFF`): foi a placa da prova do critério 4.

### ESP32-C3 — do esp32-logcat (`80:53:e0:0a:5d:ac`)
- **Portas:** ponte CH340K + USB nativa (`303A:1001`, serial `80:53:E0:0A:5D:AC`); a COM mudou de
  COM10 para COM5 entre sessões, sem efeito no testador.
- **Resultado:** **11/11**, com as duas portas agrupadas numa placa (critério 2). Mesmo chip,
  revisão e flash da outra C3; outra placa (MAC diferente), nunca misturada com ela.
- **Com um monitor na ponte (esp32-logcat):** a identificação da ponte falha "port busy" e a placa
  é testada só pela nativa, 10/10 (#69). Com a ponte já identificada e ocupada depois, as suítes
  rodam pela nativa (fallback, ADR-008 §5).
- **Armadilhas:** o CH340K reporta número de série falso (`"6"`), descartado; o firmware do
  esp32-logcat **grava o log na flash** a cada boot (não serve para a prova de hash); o reset do
  teste pela nativa aparece no monitor como restart (`reason=USB`).

### ESP32-C6 (`e8:f6:0a:f7:ff:d4`), issue #29
- **Portas:** ponte CH343 (`1A86:55D3`) + USB nativa (`303A:1001`), agrupadas numa placa (critério 2).
- **Resultado:** **11/11** (5/5 execuções seguidas em 2026-11-27); sessão `c6_both` do manual.
- **Lido:** v0.2, pacote 0, cristal 40 MHz, flash externa 16 MB `0x684018`, sem PSRAM; ROM id 13.
- **Armadilhas:** a nativa re-enumera < 2 s depois de qualquer hard reset (inclusive pela ponte);
  atrás de hub, depois de desplugar outra placa do mesmo hub, a nativa travou (`ERROR_GEN_FAILURE`
  e timeout em todo sync) até desligar e religar os cabos (#65); o firmware de exemplo foi gerado
  para 2 MB numa flash de 16 MB (o próprio app avisa `Detected size(16384k) larger than the size in
  the binary image header(2048k)`).

### ESP32-S3 (`10:51:db:84:14:0c`), issue #30
- **Portas:** ponte CH343 (`1A86:55D3`). A USB da placa, com o firmware de demonstração, é o **USB
  OTG do app** (TinyUSB, `303A:4001`, serial `123456`): listada em *Other ports*, nunca aberta.
- **Resultado:** 10 passed, 1 skipped (`usb-serial-jtag`: "native USB not connected on this board").
- **Lido:** v0.2, pacote 0, cristal 40 MHz, flash externa 16 MB quad 3,3 V `0x684018`, PSRAM 8 MB no
  encapsulamento (AP 3,3 V); ROM id 9.
- **Armadilhas:** o seletor de PHY dos GPIO19/20 está com o OTG enquanto a demo roda (com um
  firmware sem OTG a porta volta a ser `303A:1001`); o bootloader da demo tem o hash anexado
  desatualizado (`SHA-256 comparison failed … Attempting to boot anyway`), presente também
  apertando RST sem o testador — não é o testador. A segunda S3 do dono, com a mesma demo, mostra os
  mesmos dois sintomas.
- **Firmware trocado (2026-11-29):** a demo foi substituída por um hello world (LED RGB WS2812 no
  GPIO48 em vermelho fraco, cabeçalho de 16 MB; backup da flash da demo guardado pelo dono). Sem o
  OTG, a USB volta a ser `303A:1001` com o MAC (`10:51:DB:84:14:0C`) no número de série, e a S3
  passa a ser testada pelas duas portas: **11/11**. O ROM marca `rst:0x15 (USB_UART_CHIP_RESET)`
  para o reset pela nativa e `rst:0x1 (POWERON)` para o reset pela ponte (EN); o IDF confirma
  `spi_flash: detected chip: boya` para o fabricante `0x68`.

### ESP32-C5 (`38:44:be:08:1f:08` e `38:44:be:06:f7:4c`), issue #28
- **Portas:** nas duas, ponte CH340 (`1A86:7523`) + USB nativa (`303A:1001`), agrupadas numa placa
  (critério 2).
- **Resultado (2026-12-02):** **11/11** nas duas placas pela TUI da v0.1.0, com as duas portas (capturas
  do dono). Com a correção abaixo, a `1f:08` deu de novo **11/11** pelas duas portas (`--no-tui`).
- **Lido:** v1.0, pacote 0, cristal 48 MHz, flash embutida 4 MB `0x464016`, sem PSRAM no
  encapsulamento; ROM id 23. Na `1f:08`, chip, revisão, cristal, MAC e flash iguais aos do
  `esptool` v4.12.dev1 (critério 1; fixture `esp32c5.json`). A `06:f7:4c` não passou pelo `esptool`:
  a ficha dela é igual, menos o MAC.
- **Corrigido na `v0.1.1`:** `embedded-flash` mostrava "unknown size" porque a linha da C5 não tinha os
  códigos do eFuse. `FLASH_CAP = 1` é 4 MB e `FLASH_VENDOR = 1` é XMC (esptool `master`,
  `targets/esp32c5.py`, commit `589c3490`; o v4.12.dev1 não decodifica esses campos), e o JEDEC
  confirma os 4 MB. Agora: "4 MB (XMC)".
- **Firmware de fábrica** (esp32-logcat pela nativa, as duas iguais): ROM `esp32c5-eco2-20250121`,
  `rst:0x15 (USB_UART_HPSYS)`; teste de produção em Arduino (`ESP32-C5-340X / Arduino / EN /
  Production V2.0`). As linhas `MSPI Timing: Failed to allocate dummy cacheline for PSRAM` e `No core
  dump partition found` são desse firmware, e `WIFI FAIL … NOT_FOUND` é ele procurando a rede da
  fábrica (`UPAHEAD-2.4`): nada disso vem do testador, e não prova defeito no rádio.
- **Armadilha:** `--port` testa só aquela porta (ADR-010): `--port <MAC>` escolhe a nativa e, com um
  monitor serial aberto nela, dá FAIL "port busy"; com a porta da ponte, `usb-serial-jtag` sai SKIP
  "native USB not connected on this board" mesmo com a nativa ligada. Sem `--port`, testa as duas.

### ESP32-P4 (`80:f1:b2:d7:25:dc` e `80:f1:b2:d7:2f:d6`), issue #31
- **Portas:** só a USB nativa (`303A:1001`, serial = MAC no dispositivo composto pai, como nos
  outros chips); a placa não tem ponte USB-UART. Com o app de fábrica rodando, a mesma USB é o **OTG
  do app** (TinyUSB, `303A:4001`, serial `123456`): listada em *Other ports*, nunca aberta (igual à
  S3 com a demo). Para testar, a nativa precisa estar com o USB-Serial/JTAG (modo download ou app
  sem OTG); desde a `v0.1.3` o testador diz isso embaixo da porta (TUI, `--no-tui` e `--port`).
- **Resultado na `v0.1.2` (2026-12-04):** 9 passed, 1 skipped nas duas placas pela TUI (capturas do
  dono): `embedded-flash` SKIP "the ESP32-P4 eFuse map has no flash capacity field" e PSRAM
  "unknown size in package". O dono não aceitou os dois (a plataforma tem que funcionar com esse
  hardware), corrigidos na `v0.1.3`.
- **Resultado na `v0.1.3` (2026-12-04):** **10/10** na `25:dc` (sessão `p4_otg` do manual, TUI);
  `embedded-flash` "none" e PSRAM "32 MB in package (AP)". A `2f:d6`, com o app de fábrica em OTG,
  aparece em *Other ports* com a dica do modo download. Sem `uart-bridge` porque a placa não tem
  ponte (o teste não existe, não é SKIP).
- **Flash no encapsulamento: "none", pelo datasheet.** O eFuse do P4 não tem campo de flash (nem no
  mapa v1 nem no v3.0), mas a família inteira é ESP32-P4NRW16X / P4NRW32X, sem flash no
  encapsulamento (flash sempre externa, pino `VDDO_FLASH`; Datasheet v0.7, Tabela 1-1).
- **Lido:** v3.2, pacote 0, cristal 40 MHz, flash externa 16 MB `0x464018`, ROM id 18, 2 núcleos
  RISC-V + LP a 400 MHz. Na `25:dc`, chip, revisão, cristal, MAC e flash iguais aos do `esptool`
  v4.12.dev1 (critério 1; fixture `esp32p4.json`). A `2f:d6` não passou pelo `esptool`: a ficha dela é
  igual, menos o MAC.
- **PSRAM: código ADOTADO da bancada (decisão do dono, 2026-12-04).** O eFuse diz
  `PSRAM_CAP = 2`, `PSRAM_VENDOR = 1`, e nenhuma fonte da Espressif traduz esses códigos para o P4
  (esptool `master` 5cd19d9a, yaml do espefuse, ESP-IDF `master`; a TRM v1.0 pula essa palavra do
  eFuse). O que existe: o app de fábrica das duas placas mede 32 MB AP Memory (vendor id `0x0d`,
  256 Mbit, geração 4, X16), e o datasheet v0.7 só admite 16 ou 32 MB (P4NRW16X / P4NRW32X). Então
  a tabela do host traduz **2 → 32 MB** e **1 → AP**, marcados como adotados no código
  (`EFUSE_ROWS`); o código 1 de tamanho (provavelmente 16 MB) continua sem tradução. Cuidado: os
  códigos são de cada chip (na C5 o 2 é 8 MB). A leitura de verdade vem na v0.2 (`mem/psram-size`
  mede a PSRAM na placa, #84) e confirma ou derruba a adoção (critério 2 da v0.2).
- **Energia da flash no modo download (silício ≥ v3.1):** o ROM das ECO6/ECO7 entra no download
  com o LDO e os pads da flash desligados (mudança do padrão 1,8 V → 3,3 V). O `Flasher::try_connect`
  do espflash 4.5.0 liga os dois só na v3.1/v3.2 (o esptool `master`, em toda ≥ v3.1), com
  `WRITE_REG` voláteis no PMU (ADR-009, item 5). Numa revisão que o espflash não cobre, um JEDEC em
  branco sai SKIP "flash not powered: …" em vez de um FAIL falso.
- **eFuse do P4 v3.x:** o espefuse carrega o mapa "ESP32-P4 v3.0", mas `PKG_VERSION`,
  `PSRAM_CAP`, `PSRAM_VENDOR` e a revisão estão nos mesmos bits dos dois mapas (ESP-IDF v5.5.2,
  `esp_efuse_table.c` e `esp_efuse_table_v3.0.c`): o espflash 4.5.0 lê certo. Bloco eFuse v1.2.
- **Firmware de fábrica** (esp32-logcat pela nativa): ROM `esp32p4-eco7-20260109`, `rst:0x17
  (CHIP_USB_UART_RESET)` no reset pela nativa; app `wt_factory_esp32p4` (BSP da WT9932P4-TINY),
  PSRAM 32 MB, CPU 400 MHz. Ele liga o TinyUSB (vira `303A:4001`) e registra erros de BSP, SD e I2C
  por não haver tela, câmera nem cartão ligados: é do firmware de fábrica, não do testador.
- **Firmware de teste:** o IDF v5.5.2 compila para P4 **rev < v3.0** por padrão (máx. v1.99), e
  essa imagem não boota numa v3.x (e vice-versa). `firmware/sdkconfig.defaults.esp32p4` fixa v3.x
  (mín. v3.0, máx. v3.99, CPU 400 MHz); o bloco eFuse v1.2 está dentro do máx. v1.99 do IDF.

### ESP32-H2 (`48:31:b7:cc:fd:04` e `10:51:db:6b:ad:a8`), issue #100
- **Portas:** nas duas, ponte CH343 (`1A86:55D3`, com número de série USB) + USB nativa
  (`303A:1001`, serial = MAC base), agrupadas numa placa (critério 2).
- **Resultado na `v0.1.3` (2026-12-06):** **11/11** nas duas placas pela TUI, com as duas portas
  (capturas do dono), mas o `embedded-flash` mostrava "unknown size": a linha da H2 não tinha os
  códigos do eFuse (o mesmo defeito da C5 na `v0.1.0`).
- **Corrigido na `v0.1.4`:** `FLASH_CAP` 1/2/3 = 4/2/1 MB e `FLASH_VENDOR` 1–4 = XMC/GD/FM/TT
  (esptool `master`, `targets/esp32h2.py`, commit `a6a4ea0e`; o v4.12.dev1 não decodifica esses
  campos e mostra só "BLE, IEEE802.15.4"). A placa lê `FLASH_CAP = 1`, `FLASH_VENDOR = 2`, e o
  JEDEC `0xC84016` (GigaDevice, 4 MB) confirma. Agora: "4 MB (GD)". Na `cc:fd:04`, pela ponte com a
  `v0.1.4`: 10 passed + `usb-serial-jtag` SKIP só porque a nativa estava desplugada na hora.
- **Lido:** cristal 32 MHz (o H2 não usa 40 MHz), CPU 96 MHz, flash embutida 4 MB `0xC84016`, sem
  PSRAM; ROM id 16. Revisões diferentes: a `cc:fd:04` é v0.1 (bloco eFuse v0.3) e a `6b:ad:a8` é
  v1.2. Na `cc:fd:04`, chip, revisão, cristal, MAC e flash iguais aos do `esptool` v4.12.dev1
  (critério 1; fixture `esp32h2.json`). A `6b:ad:a8` não passou pelo `esptool`: a ficha dela é igual,
  menos MAC e revisão.
- **eFuse do H2 por revisão:** o IDF v5.5.2 tem dois mapas (v0.0–v1.1 e v1.2+), mas `FLASH_CAP`
  (BLK1 bit 120), `FLASH_TEMP` (123), `FLASH_VENDOR` (125) e `PKG_VERSION` (128) estão nos mesmos
  bits nos dois; o mapa novo só acrescenta campos de segurança. As duas placas são lidas pela mesma
  linha da tabela.
- **MAC de 8 bytes:** como a C6, o H2 tem 802.15.4 e o eFuse guarda o EUI-64 (`48:31:b7:ff:fe:cc:fd:04`);
  o host e o número de série USB usam o MAC base de 6 bytes.
- **Firmware de teste:** uma imagem do IDF v5.5.2 cobre H2 v0.0–v1.99 (rev mín. 0, máx. 1.99,
  bloco eFuse máx. 0.99): as duas placas usam o mesmo build, sem `sdkconfig.defaults.esp32h2`. CI de
  firmware com 7 alvos.

### Imagem de teste na RAM (spike #77, M2)
Placa de desenvolvimento: a H2 v0.1 (`48:31:b7:cc:fd:04`), só pela ponte CH343, 2026-12-07,
`esptool` v4.12.dev1 `--no-stub` (`detect_chip` + `load_ram` e leitura do console na mesma
conexão). Os números por chip ficam para a #90; o tamanho estático de cada alvo sai no resumo do
CI de firmware (passo **Size**).

| Medida (H2 v0.1) | Valor |
|------------------|-------|
| Imagem (`idf.py size`) | 154 KB; DIRAM usada 158 193 de 258 000 bytes (61 %) |
| Carga pelo ROM a 115 200 | sync 0,34–0,38 s; 174 KB do `.bin` em 13,5–15,4 s (5 segmentos) |
| Do salto ao `app_main` | 56 ms |
| Heap interno livre no `app_main` | 159 748 bytes (156 KiB), maior bloco 147 456; o heap recupera a área que o ROM usava |
| Flash | JEDEC `0xC84016`, física 4 MB, **driver 2 MB** (ver abaixo) |
| Registrador de status da flash | SR1 `0x00`, SR2 `0x00`, lido pela guarda e deixado como estava |
| Depois | hard reset pela ponte → `devkit-tester` 10 passed, `board back to its app` |

- **Tamanho da flash no app RAM:** sem bootloader, o driver usa o tamanho do cabeçalho da imagem
  (`ESPTOOLPY_FLASHSIZE`, 2 MB por padrão) e avisa `Detected size(4096k) larger than the size in
  the binary image header(2048k)`; ele recusa endereços acima disso. O tamanho real vem de
  `esp_flash_get_physical_size()` (byte de capacidade do JEDEC). Os testes de flash (#86) e o setor
  em branco nos últimos 256 KiB (#89) têm de usar o físico.
- **Armadilha do script de bancada:** o 4º argumento posicional de `esptool.cmds.detect_chip` é
  `trace_enabled`; ligado, ele imprime todo o tráfego da carga e a deixa muitas vezes mais lenta.

### Carga pelo host (spike #78, M2)
Placa de desenvolvimento: a ESP32-C3 v0.4 do esp32-logcat (`80:53:e0:0a:5d:ac`), pela ponte
CH340K e pela USB nativa, 2026-12-08, host com espflash 4.5.0 **sem stub**
(`cargo run --example load_ram -- <porta>`), imagem `build-esp32c3` (5 seções, 28 blocos
`MEM_DATA` de 6 KiB ≈ 168 KiB). Os números por chip ficam para a #90.

| Medida (C3 v0.4) | Valor |
|------------------|-------|
| Sync pelo ROM | 0,37 s (ponte), 0,33 s (nativa) |
| Carga a 115 200 (ponte) | 13,3 s (3/3) |
| Carga a 460 800 (ponte, `CHANGE_BAUDRATE`) | 3,5 s (3/3); a CH340K aguenta |
| Carga pela nativa | 0,76 s |
| Fallback (3 000 000 pedido) | `CHANGE_BAUDRATE` deu timeout → reconexão ao ROM e carga a 115 200: +3,4 s |
| `SPI_FLASH_MD5` do ROM | 3,46 s/MiB (64 KiB, 1 MiB e 4 MiB; igual pela ponte e pela nativa) |
| MD5 conferido | 64 KiB em `0x0`: MD5 do ROM = MD5 do `esptool read_flash` (lido com `--after no_reset`, sem o app rodar entre os dois) |
| Do salto ao `app_main` | 52–56 ms; console no mesmo handle, primeiro byte logo após o `MEM_END` |
| RTC WDT na nativa | não disparou: nem durante a carga (0,76 s) nem em 15 s de console (sem banner `rst:`) |
| Nativa no salto | não re-enumera: a porta continua listada e o mesmo handle lê o console |
| Depois | hard reset → `devkit-tester --no-tui` 11 passed, `board back to its app` |

Conferida também antes do PR na ESP32-C6 v0.2 da bancada (`e8:f6:0a:f7:ff:d4`, ponte CH343 e
nativa, mesmo dia), imagem `build-esp32c6` (4 seções, 26 blocos ≈ 156 KiB):

| Medida (C6 v0.2) | Valor |
|------------------|-------|
| Carga a 115 200 / 460 800 (CH343) / nativa | 12,5 s / 3,22 s (3/3) / 0,39 s (2/2) |
| `SPI_FLASH_MD5` do ROM | 1,89 s/MiB (flash Boya `0x684018`, 16 MB) |
| Do salto ao `app_main` | 85 ms; heap interno livre 373 520 bytes |
| RTC WDT na nativa / re-enumeração | nenhum reset em 15 s; a porta não re-enumera |
| Lixo no começo do console a 460 800 | às vezes também pela CH343 (1 de 3 cargas da imagem na #80), não só pela CH340K da C3 |
| Depois | `devkit-tester --no-tui` 11 passed, `board back to its app` |

### Sessão na placa pelo testador (#81, M2)
Mesma C6 v0.2, 2026-12-14, imagem `build-esp32c6` 0.1.4, `devkit-tester --yes --firmware-dir firmware`:

| Cenário | Resultado |
|---------|-----------|
| Ponte CH343 + nativa, `--no-tui` | `load/ram-image` PASS 6 de 6: 148 371 bytes em 3,35 s, 3,58 s com o handshake; 12 passed, placa de volta ao app |
| `--json` (pasta em `DKT_FIRMWARE_DIR`) | JSON válido, código 0 |
| Sem `--yes` | SKIP "needs confirmation (TUI) or --yes", código 0 |
| Pasta sem imagem | FAIL "test firmware for esp32c6 not found in <dir>", código 1 |
| Cancelamento durante a carga (Ctrl+Break) | a carga termina, hard reset, código 2 em 2,2 s, stdout vazio |
| Só pela nativa (atrás de hub) | FAIL com `os error 31` durante a carga (#73), código 1; o hard reset recupera a placa |

- Logo depois de um cancelamento a nativa ainda está re-enumerando: uma execução iniciada nesse
  instante não a encontra.
- **A flash dessa placa muda a cada boot:** o firmware do esp32-logcat grava na NVS ao subir, então
  o MD5 de `[0, 64 KiB)` muda entre execuções separadas por um hard reset. Para conferir o MD5 do
  ROM, ler e calcular sem deixar o app rodar no meio (como acima). Ela não serve para a prova de
  hash do critério 3 da v0.2 (use a C3 do bring-up).
- **Custo do `SPI_FLASH_MD5` na C3:** com `R = 1 MiB` (spec `result-protocol.md` §8) são 3,5 s por
  execução, dentro da meta de 30 s; a velocidade por chip sai da #90.
- O console da imagem começa com alguns bytes de lixo na ponte depois da carga a 460 800
  (provavelmente o que a imagem emite antes de reprogramar a UART, ainda no divisor de 460 800 que
  o ROM deixou, lido pelo host já a 115 200); a 115 200 e pela nativa não aparece. O parser do
  protocolo (#79) descarta o que não for linha `@DKT1`: o lixo cai antes da primeira linha de log
  e o `hello` vem ~200 ms depois.

### Placa desplugada no meio do teste (critério 3)
ESP32 DevKit V1 (`1c:c3:ab:d2:2a:18`), cabo puxado durante o sync da ponte, 2026-11-29: `uart-bridge`
FAIL "sync failed: port disconnected", os outros 10 `not run`, e o rodapé `✕ board not back to its
app — port disconnected` (corrigido no PR #74; antes dizia "back to its app"). Sessão gravada em
`docs/project/manual/sessions/unplug.json` (imagem no manual, §3.4); a TUI seguir respondendo é
coberto por teste (`host/src/ui/tests.rs`).

## Prova: o testador não grava na flash (critério 4, issue #32)

Feita em 2026-11-28, Windows 11, `esptool.py v4.12.dev1` (ESP-IDF v5.5.2), host na `main` depois
do PR #69. Placa: a ESP32-C3 do bring-up (`80:53:e0:0a:5d:70`, flash embutida de 4 MB XMC), **só
pela ponte CH340K (COM10)**: a USB nativa dessa placa tem mau contato e ficou desligada. A flash
estava praticamente vazia (24 bytes diferentes de `0xFF` em `0x50000`), então nenhum firmware podia
gravar nela por conta própria.

| Passo | Comando (PowerShell, IDF ativo) | SHA-256 da flash inteira (4 MB) |
|---|---|---|
| Controle 1 | `python -m esptool --port COM10 --baud 921600 read_flash 0 ALL before1.bin` | `3501df7e63899c8862f3767b654d68ca4bcbce86f2fa6a3e71c38f3dcf544543` |
| Controle 2 (após o hard reset do esptool) | idem → `before2.bin` | idêntico |
| Teste | `host\target\debug\devkit-tester.exe --no-tui --port COM10` → 10 passed, 1 skipped (`usb-serial-jtag`: nativa desligada), código 0, `board back to its app` | — |
| Depois | idem → `after.bin` | **idêntico** |

Feita com o host depois do PR #69; os PRs #70–#74 mudaram o runner (fallback de porta, retentativas,
estado do reset) mas nenhuma chamada ao espflash — a guarda `host/tests/rom_operations.rs` continua
verde. Os dois controles iguais mostram que só ligar e resetar a placa não muda a flash; o terceiro, igual
aos dois, mostra que o testador também não muda. Hash com `Get-FileHash -Algorithm SHA256`. Para
repetir em outra placa, escolha uma cujo firmware **não grave na flash** ao bootar (o do
esp32-logcat grava o log na flash e não serve) e faça sempre os dois controles antes.

## Armadilhas conhecidas (herdadas do esp32-logcat)
- **USB nativa da C6 travada (2026-11-27, Windows, atrás de hub):** depois de desplugar outra placa
  do mesmo hub, a `303A:1001` da C6 respondeu `ERROR_GEN_FAILURE` ("dispositivo não está
  funcionando") e depois deu timeout em todo sync, mesmo testada sozinha, até desligar e religar
  os dois cabos; depois disso, 5/5 execuções com 11/11. O host tenta de novo uma porta não
  primária que falha (3 tentativas, 500 ms de acomodação após a re-enumeração).
  **Causa (#65, teste A/B de 2026-11-29):** abrir a nativa enquanto ela re-enumera (`os error 31`)
  às vezes deixa o USB-Serial/JTAG **do chip** preso — sync dá timeout até um reset externo; um
  reset pelo EN (pela ponte) destrava na hora, sem tirar a energia. Ciclos ponte/nativa
  alternados: **no hub**, falha no 9º; **direto no notebook, 32/32 limpos**. Os três travamentos
  vistos (nativa da C6 duas vezes, ponte CH9102 de uma ESP32 com `Write timeout` uma vez) foram
  todos atrás do hub. Regra: ligar a placa direto no PC. Recuperação automática: issue #73.
- **Reset do chip derruba a porta nativa, seja qual for a porta usada.** Um hard reset pela
  ponte (RTS → EN) reinicia o chip inteiro, inclusive o USB-Serial/JTAG: a porta `303A:1001`
  some e volta em menos de 2 s (C3 e C6, Windows, 2026-11-26), com o mesmo número de série. O
  runner precisa esperar a porta nativa reaparecer pelo número de série antes de testá-la
  (ADR-007/008: reconexão pelo número de série, não pelo nome da COM).
- O reset **para o download** pela porta nativa (`UsbJtagSerialReset`) não derruba a porta: a
  sessão inteira roda em ~0,3 s de conexão.
- ESP32 original: com os defaults do IDF v5.5.2 o bootloader ocupa 0x66c0 de 0x7000 (só 8%
  livre). Opção de bootloader no `sdkconfig.defaults` (log verbose, secure boot) pode estourar.
- Nas pontes, `RTS` costuma ir para EN (reset) e `DTR` para o pino de boot (GPIO0/GPIO9):
  abrir a porta com os dois soltos para não segurar a placa em reset.
- Driver `usbser.sys` (porta nativa no Windows): depois de mexer no `RTS`, reescrever o `DTR`.
- O esptool v4.12 mostra "Unknown Embedded Flash" na C6 sem flash embutida (eFuse
  `FLASH_CAP = 0`): não confiar na string de features; ler o campo de eFuse.
- C6 tem MAC de 8 bytes (EUI-64, por causa do 802.15.4) além do MAC base de 6 bytes; a
  identidade da placa (ADR-008) é o MAC base, que é o que aparece no número de série USB.
- **S3 com app usando USB OTG (TinyUSB CDC):** a porta nativa aparece como `303A:4001`, número de
  série `123456` (default do TinyUSB, não é MAC), interface 0. O PHY dos GPIO19/20 é um só: o
  USB-Serial/JTAG (`303A:1001`) só existe quando o PHY não está com o controlador OTG (ROM/modo
  download, ou app sem OTG). O testador lista essa porta em "Other ports (not tested)" e nunca a
  abre (2026-11-26).
- **P4 v3.x × IDF:** sem `CONFIG_ESP32P4_SELECTS_REV_LESS_V3=n` o IDF v5.5.2 gera uma imagem para
  P4 v0.x/v1.x que o bootloader recusa numa placa v3.x. Placa P4 nova: conferir a revisão
  (`esptool chip_id`) antes de culpar o firmware.
- **ESP32 original não tem `GET_SECURITY_INFO`:** perguntado, a ROM não responde e custa 3 s de
  timeout; o host lê direto o registrador mágico (`0x40001000`), como manda a tabela de chips. O
  DevKit V1 com CH9102 só sincroniza depois de algumas tentativas de reset (~3 s; conexão inteira
  ~6,4 s); na identificação o host tenta de novo uma vez quando a conexão dá timeout.
- 12 V num pino de 3,3 V queima o chip: ponte USB-UART externa
  sempre em 3,3 V, só TX/RX/GND cruzados.
