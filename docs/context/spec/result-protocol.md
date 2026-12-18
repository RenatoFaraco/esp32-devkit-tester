# Spec — protocolo de resultados da placa (versão 1, `@DKT1`)

> Status: **proposta (v0.2)** · versão do protocolo: **1** · Contrato host ↔ firmware de teste, no
> console serial depois que a imagem RAM assume a CPU (ADR-012)
> Regras de origem: ADR-005 (linhas próprias sobre Unity), ADR-012 (imagem RAM, setor em branco,
> diário), ADR-010 (estados, `not run`, achado, códigos de saída), ADR-004 (SKIP pelo que o chip
> tem), ADR-008 (MAC = identidade), `report-json.md` (o `--json` que estes resultados alimentam).

## 1. Onde o protocolo vive

```
 host (Rust)                                   placa (ROM → imagem RAM)
 ─────────────────────────────────────────     ─────────────────────────────────────
 sessão ROM (ADR-009/012): suítes v0.1,
 SPI_FLASH_MD5, busca do setor, diário
 MEM_BEGIN/DATA/END (load_elf_to_ram) ───────▶ ROM salta para a imagem (sem reset do chip)
 porta volta a 115 200 (ponte)                 IDF sobe, console = UART0 ou USB-Serial/JTAG
                                     ◀──────── @DKT1 hello …   (repete a cada 500 ms)
 @DKT1 run flash-sector=…  ──────────────────▶
                                     ◀──────── @DKT1 begin suite=flash tests=…
                                     ◀──────── @DKT1 start … / @DKT1 test …   (por teste)
                                     ◀──────── @DKT1 end suite=flash …
                                     ◀──────── … (mem, cpu, clock)
                                     ◀──────── @DKT1 done …
 pós-verificação pelo ROM (se escreveu), hard reset → aplicação do usuário
```

O mesmo fio leva log do IDF, saída do Unity e, se a placa resetar, o banner do ROM. **Só as
linhas válidas com o prefixo `@DKT1 ` são contrato**; o resto é log (§7).

## 2. Enquadramento: bytes → linhas

- Terminador: `LF` (`0x0A`). Um `CR` (`0x0D`) imediatamente antes do `LF` é removido. O console do
  IDF converte `\n` em `\r\n` por padrão; o host aceita os dois.
- O host acumula no máximo **512 bytes** por linha. Passou disso sem `LF`: descarta até o próximo
  `LF` e conta uma linha de log `[line too long]`. Nunca aloca sem limite.
- Bytes são bytes: nenhuma decodificação de UTF-8 antes do parser. O parser só aceita registros
  ASCII; o log é guardado com `String::from_utf8_lossy` + sanitização (`report-json.md` §5.1).
- O **registro** (do `@` até o último dígito do CRC) tem no máximo **255 bytes**.

## 3. Gramática (ABNF, RFC 5234)

```
record    = prefix SP verb *(SP pair) SP "*" crc
prefix    = %s"@DKT1"
verb      = 1*16(%x61-7A / "-")                   ; minúsculas e hífen
pair      = key "=" value
key       = %x61-7A *23(%x61-7A / DIGIT / "-" / ".")
value     = 1*(vchar / pct)
vchar     = %x21-24 / %x26-7E                     ; ASCII visível, menos "%" (0x25)
pct       = "%" 2HEXDIG-UP                        ; byte qualquer
HEXDIG-UP = DIGIT / %x41-46                       ; 0-9 A-F (maiúsculas)
crc       = 4HEXDIG-UP
```

- **Um espaço** (`0x20`) entre elementos; nenhum espaço no começo, no fim ou dobrado.
- **Valor nunca vazio** e nunca com espaço: espaço vira `%20`, `%` vira `%25`, qualquer byte fora de
  `0x21`–`0x7E` vira `%HH`. O firmware só escapa esses; o host aceita `%HH` para qualquer byte.
- Chave ausente = `null`. Chave repetida no mesmo registro = registro inválido.
- **Localizar o registro numa linha:** o host procura a **última** ocorrência de `@DKT1 ` na linha
  e valida dali até o fim. Assim um registro emendado depois de um pedaço de log
  (`I (812) X: ab@DKT1 test …`) ainda é aceito se o CRC bater; o pedaço antes vai para o log.
- Valores depois de decodificados viram texto da placa: `SafeText::from_board` (só `0x20`–`0x7E`,
  128 caracteres; `report-json.md` §5.1) antes de qualquer uso.

## 4. CRC

- **CRC-16/CCITT-FALSE:** largura 16, polinômio `0x1021`, inicial `0xFFFF`, sem reflexão, xor final
  `0x0000`. Vetor de verificação: `"123456789"` → `0x29B1`.
- Cobre os bytes do `@` do prefixo até o último byte antes do espaço que precede o `*`.
- Escrito como 4 dígitos hex maiúsculos. CRC errado = registro inválido (§7).
- Implementação própria nos dois lados (~15 linhas, sem tabela); nenhum crate nem componente novo.
  Os dois lados testam o vetor acima.

## 5. Registros

`B→H` = placa para host; `H→B` = host para placa. "obr." = obrigatória.

| Verbo | Sentido | Chaves | Significado |
|-------|---------|--------|-------------|
| `hello` | B→H | `proto` obr. (`1`) · `fw` obr. (SemVer sem `v`) · `target` obr. (alvo do IDF, `^[a-z0-9]+$`) · `mac` obr. (MAC base, `report-json.md` §5.2) · `image` obr. (`full` ou `pure`, ADR-012) · `idf` (versão do IDF) · `fault` (só em build de injeção de falha: nome da falha; o host avisa no relatório e no stderr "fault-injection firmware: <nome>") | A imagem subiu. Repetido a cada **500 ms** até o `run`, por no máximo **10 s**; sem `run`, o firmware emite `abort msg=no%20run%20from%20host` e para. |
| `run` | H→B | `flash-sector` obr. (`0x` + 8 hex maiúsculos, alinhado a 4096, ou `none`) | Começa. O firmware só escreve na flash se `flash-sector` for um endereço, e só nele (ADR-012). Antes de escrever, o firmware **revalida** o endereço contra a flash que o próprio driver detectou: alinhado a 4096 e dentro dos últimos 256 KiB (`size − 0x40000 ≤ sector`, `sector + 4096 ≤ size`); senão `flash/blank-sector-write` = `fail` "host asked for sector 0x… outside the last 256 KiB of a <n> MB flash" e nada é escrito. Chave desconhecida: o firmware ignora. |
| `begin` | B→H | `suite` obr. · `tests` obr. (nomes separados por `,`, na ordem em que vai rodar) | Plano da suíte. Todo teste que o firmware conhece para a suíte aparece, inclusive os que vão ser SKIP (ADR-004). |
| `start` | B→H | `suite` obr. · `name` obr. | O teste começou: o host arma o timeout dele (§6). |
| `test` | B→H | `suite` obr. · `name` obr. · `state` obr. (`pass`/`fail`/`skip`) · `ms` obr. (inteiro ≥ 0, medido na placa) · `read` (valor no formato do catálogo, §8) · `msg` (**obr. em `fail` e `skip`**) | Resultado. Em teste que o host julga (§8, coluna "Regra do host"), `pass` quer dizer "medi" e o host compara `read`. |
| `end` | B→H | `suite` obr. · `pass` · `fail` · `skip` obr. (contagens do firmware) | Fim da suíte. |
| `done` | B→H | `pass` · `fail` · `skip` obr. (totais do firmware) | Fim da execução. O host não espera mais nada e segue para a pós-verificação/hard reset. |
| `abort` | B→H | `msg` obr. | O firmware não consegue continuar (driver de console, heap). |

`suite` e `name` seguem a regex de `report-json.md` §3.3 (`^[a-z][a-z0-9]*(-[a-z0-9]+)*$`).
Registro com verbo desconhecido é ignorado (compatibilidade aditiva, §11), chave desconhecida
também.

`msg` decodificado tem no máximo 128 caracteres; o firmware corta (terminando em `...`) para o
registro caber em 255 bytes.

## 6. Sequência e timeouts (do host)

| De | Até | Teto | Estourou |
|----|-----|------|----------|
| resposta do `MEM_END` | primeiro `hello` válido | 5 s | `load/ram-image` = `fail` "no hello from the test firmware within 5 s" |
| `run` enviado | primeiro `begin` (ou `done`) | 2 s | `load/ram-image` = `fail` "the firmware did not start after run" |
| `start` | `test` do mesmo teste | timeout do teste no catálogo (§8) | o teste = `fail` "timeout after <n> ms"; resto `not run` |
| `test`/`end`/`begin` | próximo registro | 2 s (fora de um teste) | o próximo teste planejado = `fail` "the firmware stopped responding" |
| — | `done` | soma dos timeouts do plano + 10 s | idem |

O host envia o `run` uma vez por `hello` recebido até ver um `begin` ou um `done` (o
primeiro `run` pode se perder no salto do baud). O firmware ignora `run` repetido depois do primeiro.
Um `done` sem nenhum `begin` (imagem sem suítes: `done pass=0 fail=0 skip=0`) também encerra essa
espera e vale como carga aceita.

## 7. O que o host faz com o que não é um registro válido

| Situação | O host faz |
|----------|------------|
| Linha sem `@DKT1 ` | Log: guarda as últimas **64** linhas, sanitizadas (128 caracteres cada), para diagnóstico (stderr com `--verbose`, painel de console da TUI). Nunca interpreta, nunca imprime cru. |
| Linha com `ets `, `ESP-ROM:` ou `rst:0x` no começo, durante a fase na placa | **Reset da placa.** O teste em andamento = `fail` "board reset during the test (<rst:0x..>)" (o código `rst:` sanitizado, se houver); os seguintes `not run`. |
| `@DKT1 ` com CRC errado, gramática inválida, > 255 bytes, chave obrigatória faltando, valor fora do formato (`state` desconhecido, `ms` não inteiro) | Registro **corrompido**: ignorado e contado. Nunca derruba o host. |
| `test` de um teste com `start` e sem `test` válido até o `end` da suíte | O teste = `fail` "no valid result line (<n> corrupted)". |
| `test` repetido | O teste = `fail` "duplicate result line" (vale o pior). |
| `test` fora do par `begin`/`end` da sua suíte, ou de um nome que não está no `begin` | Se o teste está no catálogo: `fail` "result outside its suite". Se não está: ignorado, diagnóstico. |
| Nome no catálogo do host que o `begin` não traz | O teste = `fail` "the firmware did not plan this test" (firmware e host fora de sincronia). |
| Nome no `begin` que o catálogo do host não tem | Ignorado, diagnóstico (firmware mais novo que o host não quebra o relatório). |
| `hello` com `proto` ≠ 1, `fw` ≠ a versão esperada pelo host, `target` ≠ chip detectado ou `mac` ≠ `board.mac` | `load/ram-image` = `fail` com o campo divergente ("firmware 0.2.1 but the host expects 0.2.0"); nada roda. |
| Contagens de `end`/`done` diferentes do que o host recebeu | Só diagnóstico: o host conta os próprios. |
| Porta desconectada | ADR-010 §3: o teste em andamento `fail`, os seguintes `not run`; hard reset impossível é dito no relatório. |

## 8. Catálogo da v0.2

Colunas: **Quem** = quem executa (`host` pelo ROM, `fw` pelo firmware). **`read` no fio** = formato do
valor no registro `test`. **Regra do host** = como o host decide o estado final quando o firmware
manda `pass` (vazio: o estado do firmware vale). **SKIP quando** = condições, com o motivo exato.
O par `suite/name` é o mesmo no `--json` (`report-json.md` §4).

### `flash` (somados aos dois testes da v0.1)

| Teste | Quem | `read` no fio | Regra do host | SKIP quando | Timeout |
|-------|------|---------------|---------------|-------------|---------|
| `pending-restore` | host | — | Existe só se havia diário para esta placa no começo (como `port/uart-bridge`, `report-json.md` D7). Roda em qualquer escolha de consentimento, com ou sem `--yes` e com `--no-flash-write` (ADR-012, "Restauração pendente"). `pass` com `read` "sector 0x00FFF000 already blank" ou "sector 0x00FFF000 restored" (só se o setor era exatamente o padrão do teste). `fail`, **sem tocar no setor e mantendo o diário**: "sector 0x00FFF000 changed since the interrupted run: left untouched (see --forget-restore)" · "restore journal unreadable (<motivo>)" · "journal is for <alvo> but the board is <alvo>" · "sector 0x00FFF000 is outside this board's flash" · "cannot verify the sector: Secure Download Mode" · "flash encryption or secure boot enabled: not restoring". `fail` também se o MD5 depois da restauração não for o do setor em branco ("restore did not verify"). | — | 10 s |
| `jedec-from-app` | fw (`esp_flash_read_id`) | `0x` + 6 hex maiúsculos | igual ao `read` de `flash/jedec-id` | imagem `pure`: "the ESP32 test image runs without the flash driver" | 2 s |
| `read-crosscheck` | fw: MD5 de `[0, R)` lido pelo driver do app; host: `SPI_FLASH_MD5` do ROM na mesma região, antes da carga | 32 hex minúsculos | iguais; senão `fail` "app and ROM read different data from the flash" | imagem `pure`; `flash/jedec-id` falhou | 10 s |
| `blank-sector-write` | fw: programa padrão `0x55`/`0xAA` por página, confere, apaga, confere `0xFF` | endereço do setor (`0x` + 8 hex) | pós-verificação pelo ROM: MD5 do setor = em branco; senão `fail` e restauração (ADR-012) | `run flash-sector=none` por um destes, com o motivo dito pelo host: "flash writes not allowed (--no-flash-write)" · "no blank 4 KiB sector in the last 256 KiB" · "flash encryption or secure boot enabled: no writes" · "cannot record the restore journal" · "flash size unknown (flash/jedec-id failed)" · imagem `pure` | 5 s |

**Padrão do `blank-sector-write`** (o host precisa dele para o `pattern_md5` do diário, ADR-012): as
16 páginas de 256 bytes do setor, página de índice par toda `0x55`, ímpar toda `0xAA`. O firmware
programa as 16 páginas, confere o setor inteiro contra o padrão, apaga o setor e confere `0xFF`.
Mudar o padrão é mudança de contrato (spec, os dois lados e o teste do MD5 no mesmo commit); diários
antigos continuam válidos porque carregam o próprio `pattern_md5`.

`R = min(1 MiB, tamanho da flash)` — provisório: o spike mede a velocidade do `SPI_FLASH_MD5` do ROM
em cada chip e pode reduzir `R`; o valor fica nesta tabela.

### `load`

| Teste | Quem | `read` | Regra do host | SKIP quando | Timeout |
|-------|------|--------|---------------|-------------|---------|
| `ram-image` | host | — (host escreve "`<n>` bytes in `<ms>` ms, firmware `<fw>`") | `pass` se o `MEM_*` terminou e o `hello` confere (§7); `fail` se nenhum diretório foi configurado ("no test firmware folder: use --firmware-dir or DKT_FIRMWARE_DIR"), a imagem do alvo não foi achada ("test firmware for esp32c6 not found in <dir>"), há mais de uma imagem para a mesma revisão ("more than one test image for v<rev>: <pastas>"), a carga falhou ou o `hello` diverge | "needs confirmation (TUI) or --yes" · "Secure Download Mode: the ROM refuses to load code into RAM" · há imagem do alvo, mas nenhuma para a revisão de silício lida (ADR-012, emenda de 2026-12-04): "no test image for <chip> v<rev>" · revisão não lida (sem ela não se escolhe imagem): "not run: rom/revision failed" | 60 s (carga) + §6 |

### `mem`

| Teste | Quem | `read` no fio | Regra do host | SKIP quando | Timeout |
|-------|------|---------------|---------------|-------------|---------|
| `sram-march` | fw: March C- nos blocos livres de `MALLOC_CAP_INTERNAL` | `<testados>/<total do heap interno>` em bytes | — (host mostra "`<n>` KiB of `<m>` KiB internal heap") | — | 10 s |
| `psram-size` | fw (`esp_psram_get_size`) | bytes | Se o eFuse declara PSRAM no encapsulamento (`efuse/psram`): tamanho igual, senão `fail` "detected <n> MB, eFuse declares <m> MB". Se o eFuse diz nenhuma: `pass` (PSRAM externa de módulo). Firmware `skip` com o eFuse declarando PSRAM → `fail` "eFuse declares <m> MB PSRAM in package but the firmware found none". | firmware: "no PSRAM found" ou "chip has no PSRAM support"; imagem `pure` | 3 s |
| `psram-march` | fw: March C- nos blocos livres de `MALLOC_CAP_SPIRAM` | `<testados>/<total>` em bytes | — | como `psram-size` | 60 s |

### `cpu`

| Teste | Quem | `read` no fio | Regra do host | SKIP quando | Timeout |
|-------|------|---------------|---------------|-------------|---------|
| `cores` | fw: uma tarefa fixada em cada núcleo HP, cada uma marca que rodou | número de núcleos que rodaram | igual a `cores` da tabela (campo **invariante**: divergência = `fail` + achado, ADR-010 §2). O LP core (C6/C5) não conta. | — | 2 s |
| `clock` | fw: contador de ciclos da CPU contra o `esp_timer` por 100 ms | `<configurado kHz>/<medido kHz>` | `|medido − configurado| ≤ 1 %` | — | 2 s |

### `clock`

| Teste | Quem | `read` no fio | Regra do host | SKIP quando | Timeout |
|-------|------|---------------|---------------|-------------|---------|
| `xtal-vs-host` | fw: emite `start`, espera 2000 ms pelo `esp_timer`, emite `test`; host: mede pelo relógio do PC o intervalo entre receber `start` e `test` | µs medidos pelo `esp_timer` | `|host − placa| ≤ 2 %`; senão `fail` "board clock runs <n> % fast/slow (crystal or PLL configuration)". Pega cristal de 26 MHz numa configuração de 40 (35 %), não deriva de ppm. | — | 5 s |
| `temp-sensor` | fw (driver `temperature_sensor`) | décimos de °C, inteiro com sinal | entre −10,0 e 85,0 °C | firmware, por `SOC_TEMP_SENSOR_SUPPORTED`: "chip has no temperature sensor driver" | 2 s |

### Encadeamento de `not run` (ADR-010 §3)
- `flash/pending-restore` `fail` → `load/ram-image` e todos os testes `fw`: `skip` "not run:
  flash/pending-restore failed".
- `load/ram-image` `fail` → todos os testes `fw`: "not run: load/ram-image failed"; `skip` →
  "not run: load/ram-image skipped".
- Teste `fw` que derruba a sessão (timeout, reset, desconexão) → os seguintes "not run: <suite>/<name> failed".

## 9. Do protocolo ao `Report` e ao `--json`

- **Nada muda no schema:** `schema_version` continua `1`. A v0.2 só soma valores ao enum aberto
  `suite` (`load`, `mem`, `cpu`, `clock`) e testes ao catálogo (`report-json.md` §6: aditivo).
- Ordem das suítes no `tests[]`: `port`, `rom`, `efuse`, `flash`, `load`, `mem`, `cpu`, `clock`.
  Na `flash`, os quatro novos vêm depois de `jedec-id` e `size`, na ordem da tabela acima.
- `duration_ms` = `ms` do firmware nos testes `fw`; duração medida pelo host nos testes `host`.
- `expected` = o lado da regra do host, já formatado (`"8 MB"`, `"0x684018"`, `"160 MHz"`;
  `"2"` em `cpu/cores`, na notação do campo `cores` da tabela, como os achados da v0.1); `null`
  quando não há regra.
- `read` = o `read` do fio, formatado pelo host para leitura humana (`"8 MB"`, `"159.99 MHz"`,
  `"31.5 C"`, `"320 KiB of 352 KiB internal heap"`). O valor cru não vai para o JSON.
- `reason` em `fail`/`skip` vindos do firmware = o `msg` dele, sanitizado como texto da placa (128
  caracteres). É a única mudança de significado em relação ao "texto do host" do `report-json.md`
  §3.3, e continua ASCII imprimível; ver a nota lá.
- `finding` só em `cpu/cores` na v0.2 (campo `cores` da tabela).
- Testes que não rodaram por falta de consentimento, Secure Download Mode etc. aparecem como `skip`
  com motivo: nenhum é omitido (ADR-004). Código de saída: ADR-010 §5, sem mudança.

## 10. Exemplos

O CRC dos exemplos está escrito como `*....`: os registros reais, com CRC calculado, ficam nas
fixtures `host/tests/fixtures/protocol/` capturadas de cada placa (CONVENTIONS §6, bytes exatos).
Um teste do host recalcula o CRC dos exemplos desta seção (trocando `....`) e valida a gramática,
para a spec não divergir do parser.

<!-- example: session-c6 -->
```
I (31) cpu_start: Unicore app
I (184) main_task: Calling app_main()
@DKT1 hello proto=1 fw=0.2.0 target=esp32c6 mac=e8:f6:0a:f7:ff:d4 image=full idf=v5.5.2 *....
@DKT1 run flash-sector=0x00FFF000 *....
@DKT1 begin suite=flash tests=jedec-from-app,read-crosscheck,blank-sector-write *....
@DKT1 start suite=flash name=jedec-from-app *....
@DKT1 test suite=flash name=jedec-from-app state=pass ms=1 read=0x684018 *....
@DKT1 start suite=flash name=read-crosscheck *....
@DKT1 test suite=flash name=read-crosscheck state=pass ms=74 read=3f1c0d8e2b7a4c59a1e0f6d2c8b9e4a7 *....
@DKT1 start suite=flash name=blank-sector-write *....
@DKT1 test suite=flash name=blank-sector-write state=pass ms=118 read=0x00FFF000 *....
@DKT1 end suite=flash pass=3 fail=0 skip=0 *....
@DKT1 begin suite=mem tests=sram-march,psram-size,psram-march *....
@DKT1 start suite=mem name=sram-march *....
@DKT1 test suite=mem name=sram-march state=pass ms=412 read=327680/360448 *....
@DKT1 test suite=mem name=psram-size state=skip ms=0 msg=chip%20has%20no%20PSRAM%20support *....
@DKT1 test suite=mem name=psram-march state=skip ms=0 msg=chip%20has%20no%20PSRAM%20support *....
@DKT1 end suite=mem pass=1 fail=0 skip=2 *....
@DKT1 done pass=4 fail=0 skip=2 *....
```
As duas primeiras linhas são log (sem banner do ROM: a carga pela RAM não reseta o chip); a linha
`run` é do host. Um teste `skip` não precisa de `start` (não rodou nada para cronometrar).

<!-- example: fail-march -->
```
@DKT1 test suite=mem name=sram-march state=fail ms=97 read=131072/360448 msg=mismatch%20at%200x4087A3C0:%20wrote%200x55555555%20read%200x55545555 *....
```

<!-- example: spliced -->
Reset no meio de uma linha: o registro cortado é inválido (CRC), o banner do ROM marca o reset.
```
@DKT1 test suite=mem name=psram-mar
ESP-ROM:esp32s3-20210327
rst:0xc (RTC_SW_CPU_RST),boot:0x8 (SPI_FAST_FLASH_BOOT)
```

## 11. Versionamento

- Versão maior no prefixo: `@DKT1`. O host v0.2 só entende `@DKT1`; `@DKT2 ` é log para ele.
- **Aditivo, mantém `@DKT1`:** verbo novo, chave nova (opcional), suíte/teste novo no catálogo,
  valor novo de `image`.
- **Troca para `@DKT2`:** mudar gramática, escape, CRC, significado ou obrigatoriedade de chave,
  remover verbo, mudar o handshake.
- `hello fw=` amarra o catálogo: o host só aceita a versão de firmware que ele carrega (são a
  mesma release). Não há negociação.

## 12. Plataformas (ADR-007)

Idêntico em Windows, WSL2, Linux e macOS: só bytes ASCII, terminador LF/CRLF aceitos, nenhum nome
de porta. Pela ponte o console roda a 115 200 baud; pela nativa (USB full-speed) o baud é ignorado.
A troca de baud da carga (ADR-012) acontece antes do primeiro `hello`, por isso o `hello` se repete.

## 13. Para quem implementa

- **Host:** parser puro (bytes → linhas → registros) sem I/O, na camada `probe` (a sessão na placa é
  conversa com o chip); o `runner` aplica timeouts e regras do catálogo; o `report` não conhece o
  protocolo. Testes mínimos: vetor do CRC; cada linha da §7; escapes `%HH` (inclusive `%00`, `%1B`);
  linha de 10 KB; UTF-8 inválido; registro emendado depois de log; exemplos desta seção; fixtures
  reais das 7 placas com o banner do ROM; nenhum `panic` com bytes aleatórios (teste de propriedade
  com gerador simples, sem crate nova).
- **Firmware:** emissor `dkt_report` com uma única escrita por registro (`fwrite` + `fflush` de
  `stdout`, sob a trava do newlib); escape e CRC próprios, com teste Unity do vetor; leitura do
  `run` pelo driver do console (UART0 ou USB-Serial/JTAG); nenhuma outra tarefa loga durante os
  testes (nível de log `WARN`).
