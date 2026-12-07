# Compatibilidade por chip — o que o testador faz em cada ESP32

> Atualizado em 2026-12-06 (release `v0.1.4`; M2 em andamento). Mudou o que um chip suporta, o
> que o testador implementa ou o que a bancada validou? Atualize esta matriz **no mesmo PR**, e a
> tabela resumida do `README.md` com ela.

## 1. Três camadas, três fontes

Um teste só roda numa placa se as três camadas deixarem. Cada camada tem **uma** fonte canônica;
este documento cruza as três e não repete o que está nelas.

| Camada | Pergunta | Fonte canônica |
|--------|----------|----------------|
| **Silício (SoC)** | O chip tem o recurso? (núcleos, PSRAM, USB-Serial/JTAG, rádios) | Tabela de capacidades `host/src/chips.rs` (ADR-004), com datasheet/TRM citado em cada linha; no firmware, `soc/soc_caps.h` |
| **Testador** | O testador implementa esse teste para esse chip? Em que versão? | Esta matriz, a partir dos PRDs e do catálogo (`report-json.md` §4, `result-protocol.md` §8) |
| **Placa** | Nesta placa o recurso está ligado e acessível? (porta nativa conectada, USB com o OTG do app, módulo com PSRAM externa) | Descoberto na execução; as placas reais e as armadilhas em `hardware.md` |

Exemplo: a ESP32-S3 **tem** USB-Serial/JTAG no silício, o testador **implementa**
`port/usb-serial-jtag` desde a v0.1, mas a S3 da bancada com a demo de fábrica usa o PHY para o
USB OTG do app — **nesta placa** o teste sai SKIP "native USB not connected on this board".

## 2. Estados de capacidade (do produto)

Descrevem o que o **produto** promete para um par chip × teste. Não são resultados de execução.

| Estado | Significado | O que aparece numa execução |
|--------|-------------|-----------------------------|
| `validated` | Implementado e conferido numa placa real desse chip (contra o `esptool` ou o critério do PRD), registrado em `hardware.md` | PASS ou FAIL (o veredito da placa) |
| `untested` | Implementado (linha na tabela, build no CI), sem placa desse chip na bancada ainda | PASS ou FAIL, mas sem garantia de que o testador está certo para esse chip |
| `limited` | Implementado com uma limitação documentada (nota da célula) | PASS/FAIL com a cobertura dita no `read` |
| `planned` | Está num PRD; ainda não implementado | o teste não existe nesta versão |
| `unsupported` | O chip tem o recurso, mas o testador não o testa nesse chip, por uma decisão registrada (nota da célula) | SKIP com o motivo |
| `n/a` | O chip não tem o recurso | SKIP com o motivo (ADR-004: nunca FAIL, nunca omitido) |

Estados de **execução** continuam os do ADR-010: `pass`, `fail`, `skip` (e "não rodou" é `skip`
com motivo `not run: …`). `untested` nunca é anunciado como suporte confirmado; `n/a` e
`unsupported` nunca viram FAIL.

## 3. Chips

| Chip | Na tabela do host | Placa na bancada | Identificação (v0.1) |
|------|:-:|---|---|
| ESP32 | sim | ESP32 DevKit V1 (D0WD-V3) | `validated` |
| ESP32-C3 | sim | duas DevKit C3 (C3FH4) | `validated` |
| ESP32-C5 | sim | duas placas C5 v1.0 (#28) | `validated` (`v0.1.1`) |
| ESP32-C6 | sim | DevKit C6 | `validated` |
| ESP32-S3 | sim | DevKit S3 (S3R8) | `validated` |
| ESP32-P4 | sim | duas WT9932P4-TINY, silício v3.2 (#31) | `validated` (`v0.1.2`; sem SKIP desde a `v0.1.3`) |
| ESP32-H2 | sim | duas placas H2FH4, silício v0.1 e v1.2 (#100) | `validated` (`v0.1.4`) |
| ESP32-S2, ESP32-C2, ESP32-C61, ESP8266 | **não** | — | **fora do escopo**: o host diz "<chip> is not in the capability table" e não testa nada |

Entrar um chip novo = linha em `chips.rs` com fonte + alvo na matriz de build do firmware + bring-up
em `hardware.md` (ADR-004). Pertencer à família ESP32 não basta para constar aqui.

## 4. Matriz teste × chip

Ordem das colunas = ordem da tabela do host. Notas numeradas no fim da seção.

### v0.1 — Identificar (entregue, `v0.1.0`; C5 em `v0.1.1`, P4 em `v0.1.2`, H2 em `v0.1.4`)

| Teste | ESP32 | C3 | C5 | C6 | S3 | P4 | H2 |
|-------|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| `port/uart-bridge` ¹ | validated | validated | validated | validated | validated | untested ¹² | validated |
| `port/usb-serial-jtag` | n/a ² | validated | validated | validated | validated ³ | validated ³ | validated |
| `rom/*` (identidade, revisão, cristal, MAC no eFuse) | validated | validated | validated | validated | validated | validated | validated |
| `efuse/*` (pacote, PSRAM e flash no encapsulamento) | validated | validated | validated ¹¹ | validated | validated | validated ¹³ | validated ¹⁶ |
| `flash/jedec-id`, `flash/size` | validated | validated | validated | validated | validated | validated ¹⁴ | validated |

### v0.2 — Testes na placa (M2, corrente)

| Teste | ESP32 | C3 | C5 | C6 | S3 | P4 | H2 |
|-------|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| `flash/pending-restore` (host) | planned | planned | planned | planned | planned | planned | planned ⁴ |
| `load/ram-image` | planned (imagem pura) | planned | planned | planned | planned | planned ¹⁵ | planned ⁴ |
| `flash/jedec-from-app`, `flash/read-crosscheck` | unsupported ⁵ | planned | planned | planned | planned | planned | planned ⁴ |
| `flash/blank-sector-write` | unsupported ⁵ | planned | planned | planned | planned | planned | planned ⁴ |
| `mem/sram-march` | limited ⁶ | limited ⁶ | limited ⁶ | limited ⁶ | limited ⁶ | limited ⁶ | limited ⁶ ⁴ |
| `mem/psram-size`, `mem/psram-march` | unsupported ⁵ | n/a | planned ⁷ | n/a | planned ⁷ | planned ⁷ | n/a |
| `cpu/cores`, `cpu/clock` | planned | planned | planned | planned | planned | planned ¹⁵ | planned ⁴ |
| `clock/xtal-vs-host` | planned | planned | planned | planned | planned | planned | planned ⁴ |
| `clock/temp-sensor` | n/a ⁸ | planned | planned | planned | planned | planned | planned ⁴ |

Na v0.2 todo `planned` vira `validated` só depois do critério do PRD na placa da bancada; o
`limited` de `sram-march` é a limitação permanente da imagem RAM, não um estado provisório.

### v0.3 e v0.4 (rascunho: só o que os ADRs/PRDs já dizem)

| Recurso | ESP32 | C3 | C5 | C6 | S3 | P4 | H2 |
|---------|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| JTAG (v0.3) | planned, sonda externa ⁹ | planned | planned | planned | planned | planned | planned |
| Wi-Fi 2,4 GHz (v0.4) | planned | planned | planned | planned | planned | n/a ¹⁰ | n/a |
| Wi-Fi 5 GHz (v0.4) | n/a | n/a | planned | n/a | n/a | n/a | n/a |
| BLE (v0.4) | planned | planned | planned | planned | planned | n/a ¹⁰ | planned |
| IEEE 802.15.4 (v0.4) | n/a | n/a | planned | planned | n/a | n/a | planned |

### Notas
1. Existe só quando a placa tem ponte USB-UART (camada placa). Validado com CH9102, CH340, CH340K e CH343
   (CH343 também na H2).
2. O ESP32 original não tem USB-Serial/JTAG: SKIP "chip has no USB-Serial/JTAG; JTAG needs an
   external probe (GPIO12-15)".
3. Com um app que usa USB OTG, a porta é `303A:4001` e o teste sai SKIP (camada placa);
   validado com um firmware sem OTG (`hardware.md`).
4. A `v0.2.0` não tem critério de aceite para a H2 (PRD v0.2, "Chips"): entra depois da
   identificação validada, na sua release. Até lá, no máximo `untested`. A P4 entrou nos critérios
   em 2026-12-04 (decisão do dono).
5. O ESP32 original só aceita a imagem RAM **pura** (sem driver de flash, cache nem PSRAM; ADR-012):
   SKIP "the ESP32 test image runs without the flash driver". Os testes de flash pelo ROM da v0.1
   continuam rodando.
6. March C- só nos blocos livres do heap interno: a imagem de teste e o ROM ocupam o resto
   (ADR-012). O relatório diz "<n> KiB of <m> KiB internal heap".
7. Só se o chip do encapsulamento ou o módulo tiver PSRAM (camada placa); sem PSRAM detectada e
   sem PSRAM no eFuse: SKIP "no PSRAM found". A S3 da bancada (8 MB no encapsulamento) é a
   referência do critério 2. PSRAM num app RAM ainda depende do spike #77.
8. O IDF não tem driver do sensor de temperatura para o ESP32 original
   (`SOC_TEMP_SENSOR_SUPPORTED`): SKIP "chip has no temperature sensor driver".
9. JTAG nos GPIO12–15 com uma sonda (ESP-Prog/FT2232); sem sonda, SKIP com motivo. Backend:
   ADR-006 (proposta).
10. O P4 não tem rádio no chip; as DevKits usam um coprocessador de rádio (PRD v0.4, R4).
11. Validado o caso das placas da bancada (flash de 4 MB XMC, sem PSRAM no encapsulamento). Os
    códigos de PSRAM (4 e 8 MB) vêm do esptool e não foram vistos numa placa.
12. As placas P4 da bancada só têm a USB nativa; o teste da ponte é o mesmo dos outros chips, sem
    placa P4 com ponte para conferir.
13. Silício v3.2. `efuse/embedded-flash` = "none" pelo datasheet (nenhuma P4 tem flash no
    encapsulamento; o eFuse não tem o campo). PSRAM: **código adotado da bancada**, não da
    Espressif (2 → 32 MB, 1 → AP; decisão do dono, 2026-12-04; `hardware.md`): nenhuma fonte
    publicada traduz os códigos da P4. A v0.2 mede o tamanho na placa e confirma a adoção.
14. Silício ≥ v3.1 entra no download com a flash desligada; o espflash 4.5.0 a liga só na v3.1/v3.2.
    Noutra revisão, um JEDEC em branco sai SKIP "flash not powered: …", não FAIL.
15. P4: imagem por família de silício (ADR-012, emenda de 2026-12-04) e clock por revisão (ADR-004,
    emenda): v3.x `planned` com critério; v0.x/v1.x `untested` (sem placa); revisão sem imagem →
    SKIP "no test image for ESP32-P4 v<rev>".
16. Validado nas duas H2 da bancada (v0.1 e v1.2: 4 MB GD no encapsulamento, sem PSRAM); os
    outros códigos (2 e 1 MB; XMC, FM, TT) vêm do esptool `master` e não foram vistos numa placa.

## 5. Ambiente das validações

Tudo o que está `validated` foi conferido em Windows 11 + PowerShell, placas ligadas direto no PC
(sem hub; nas C5 e nas H2 a ligação não foi registrada), host da `main` da data registrada, ESP-IDF v5.5.2 e `esptool` v4.12.dev1 como
referência. Datas, MAC de cada placa e saídas: `hardware.md`; fatos de referência por chip:
`host/tests/fixtures/<chip>.json`. Linux compila e passa nos testes do host no CI, mas nenhuma
placa foi validada fora do Windows (ADR-007).
