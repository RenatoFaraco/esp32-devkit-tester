# ADR-012: "A placa sai como entrou" na v0.2 — firmware de teste só na RAM, um setor em branco como único ponto de escrita
- Status: aceita (2026-12-08, depois dos spikes #77 e #78 na placa de desenvolvimento; números
  por chip na #90)
- Data: 2026-11-29 · revista em 2026-11-30 (restauração pendente só do que é provadamente nosso,
  diário ilegível, limites do setor no firmware; caso de segurança em
  [`flash-safety.md`](../flash-safety.md))
- Refina: ADR-003 (não destrutivo) e ADR-009 (lista fechada do que o host faz com a placa)

## Contexto

O PRD v0.2 traz o firmware de teste (C/ESP-IDF, ADR-001) e o requisito do dono: o conteúdo da
flash depois do teste é idêntico ao de antes (hash da flash inteira), **também se a execução for
interrompida** (a próxima conexão termina a restauração antes de qualquer outra coisa); nada do
firmware de teste sobra na flash, em partição ou em NVS; eFuse nunca. O critério é o hash, não o
método.

### O que o silício oferece

- **ROM bootloader em modo download** (strapping GPIO0/GPIO9 = 0 no reset). Comandos que importam
  aqui, pela tabela da Espressif (*esptool — Serial Protocol*, "Supported by stub loader and ROM
  loader"): `MEM_BEGIN/MEM_DATA/MEM_END` (escrever na SRAM e saltar para um ponto de entrada),
  `SPI_FLASH_MD5` (o próprio chip lê uma região da flash e devolve o MD5 — **só leitura, sem
  transferir os dados**), `FLASH_BEGIN/DATA/END` e `FLASH_DEFL_*` (apagar + programar),
  `CHANGE_BAUDRATE`. **Só o stub** tem `READ_FLASH` (0xD2), `ERASE_FLASH`, `ERASE_REGION`. Em
  *Secure Download Mode* o ROM aceita só `SYNC`, `SPI_ATTACH`, `SPI_SET_PARAMS`,
  `CHANGE_BAUDRATE`, `FLASH_BEGIN/DATA/END` e `GET_SECURITY_INFO`: nada de `MEM_*`, nada de
  leitura.
- **Ler a flash sem stub** só pelo `READ_FLASH_SLOW` (0x0E), 64 bytes por comando
  (`Flasher::read_flash_rom` no espflash 4.5.0, `flasher/mod.rs:1312`): 4 MB = 65 536 idas e voltas;
  com a latência USB de uma ponte, dezenas de minutos. Na prática, backup da flash exige o stub.
- **SRAM interna** (datasheets, seção *Memory*; conferir ao preencher a tabela de capacidades):
  ESP32 520 KB · C3 400 KB (16 KB podem ir para cache) · C5 384 KB HP · C6 512 KB HP · S3 512 KB ·
  P4 768 KB HP (L2MEM) · H2 320 KB. O ROM em modo download ocupa o topo da DRAM com a própria
  pilha e dados. PSRAM só na S3 da bancada (8 MB no encapsulamento, eFuse).
- **ESP-IDF v5.5.2 sabe gerar um app que roda inteiro na RAM:** `CONFIG_APP_BUILD_TYPE_RAM`
  ("Build app runs entirely in RAM", `Kconfig` da raiz do IDF), carregado pelo ROM com
  `esptool --no-stub load_ram`. A Espressif testa isso no próprio CI
  (`tools/test_apps/system/ram_loadable_app`, `pytest_ram_loadable_app.py`): esp32, s2, s3, c2, c3,
  c6, h2, c61 em runner genérico; c5 e p4 em runner próprio. Há duas variantes:
  - **completa** (`APP_BUILD_TYPE_RAM`): inicializa cache/MMU, driver `spi_flash` e PSRAM
    (`mspi_init` em `esp_system/port/cpu_start.c`);
  - **pura** (`APP_BUILD_TYPE_PURE_RAM_APP`): sem flash, cache, MMU nem PSRAM, ~26 KB a menos de RAM.
    O README do exemplo diz que **no ESP32 original só a pura cabe** ("limited by its RAM
    layout").
- **O que o startup de um app RAM faz com a flash** (IDF v5.5.2, lido no código):
  `bootloader_flash_hardware_init()` (`bootloader_flash_config_<chip>.c`) monta um cabeçalho fixo
  **DIO**, roda o `bootloader_flash_xmc_startup()` (comandos de power-down/release, voláteis, os
  mesmos que o bootloader do IDF roda em todo boot), chama `bootloader_flash_unlock()` e termina
  com `bootloader_enable_wp()` (WRDI, volátil). O `bootloader_flash_unlock()` **escreve o
  registrador de status da flash (não volátil) se algum bit de proteção estiver ligado**
  (`bootloader_flash.c:730-797`); ele é `weak`, então o nosso firmware pode substituí-lo. O
  `esp_flash` só mexe no bit QE em modo quad: "By default, we don't clear the QE bit even the
  flash mode is not QIO or QOUT" (`spi_flash_chip_generic.c:826-854`; os drivers GD/ISSI passam
  pelo mesmo caminho).
- **espflash 4.5.0** (código local): `Flasher::load_elf_to_ram` (só segmentos fora do mapa da flash,
  senão `ElfNotRamLoadable`; blocos `MEM_DATA` de 6 KB; `MEM_END` com o ponto de entrada);
  `Flasher::checksum_md5` (`SPI_FLASH_MD5`); `Flasher::change_baud`; `write_bin_to_flash` sem stub
  usa `FLASH_BEGIN/DATA/END` do ROM e, pela porta nativa, desliga o RTC WDT com três `WRITE_REG`
  (`target/flash_target/esp32.rs:85-105`, voláteis); `Connection::into_serial` devolve a porta
  crua para ler o console depois do salto.
- **Medido na bancada** (esptool com stub, 921 600 baud pela ponte): ler 4 MB ≈ 57 s, 16 MB ≈ 222 s.
  Restaurar custa ao menos o mesmo, mais o apagamento.

## Opções

### (a) Firmware de teste só na RAM
O host carrega a imagem RAM pelo ROM (`MEM_*`), lê o console, faz hard reset. A flash nem é
endereçada para escrita.
- Ganhos: nada persistente muda **por construção**; interrupção em qualquer ponto não deixa nada
  para restaurar; sem stub; carga pequena (a imagem cabe na SRAM, ~100–300 KB: segundos).
- Custos: o firmware ocupa a SRAM que quer testar (código em IRAM, não em cache de flash): o
  March C- cobre só o heap interno livre, e a cobertura tem de ser **dita** no relatório. ESP32
  original só com a imagem pura: sem driver de flash nem PSRAM nele. PSRAM num app RAM ainda não
  foi visto funcionando por nós (a medir na S3). Nenhum teste de escrita/apagamento da flash.

### (b) Backup da flash inteira → gravar → testar → restaurar → conferir hash
- Ganhos: firmware de teste normal, com código em flash (mais SRAM livre para o teste); qualquer
  teste de flash possível; Wi-Fi/BLE da v0.4 caberiam.
- Custos, todos do hardware ou da bancada:
  - **exige o stub** (o ROM não tem leitura rápida): reverte a decisão central do ADR-009;
  - **tempo por execução**: ~2 min (4 MB) a ~8 min (16 MB) só de backup + restauro, a 921 600 baud,
    numa ferramenta de "aperta uma tecla";
  - **janela de risco do tamanho da flash inteira**: entre o primeiro apagamento e o fim do
    restauro, minutos em que um cabo puxado deixa a placa sem o firmware do usuário;
  - **o backup é dado do usuário em disco**: firmware dele e NVS (senhas de Wi-Fi, chaves). Guardar
    isso no PC é pior do que o mapa de portas que o ADR-008 já recusou persistir;
  - **Secure Download Mode** impede a leitura: a opção não existe nessas placas;
  - **flash cifrada**: o restauro cru funcionaria byte a byte, mas é mexer em placa de produção.

### (c) Híbrido: RAM para os testes; um único setor de 4 KB **já em branco** como ponto de escrita
(a) para tudo, mais um teste de escrita/apagamento num setor que está todo `0xFF` antes do teste:
restaurar = apagar. O host acha o setor **pelo ROM, sem ler dados** (`SPI_FLASH_MD5` do setor
comparado com o MD5 de 4096 × `0xFF`), registra a intenção num diário no PC **antes** de a placa
escrever, e confere pelo ROM depois.
- Ganhos: os de (a), mais um teste real do caminho de programação/apagamento da flash (pega flash
  falsificada ou gasta); nenhum dado do usuário sai da placa; a janela de risco é um setor por
  poucas centenas de ms; a recuperação usa só o ROM (`FLASH_BEGIN/DATA/END`, 4 KB a 115 200 baud:
  < 1 s); continua sem stub.
- Custos: diário no PC e o código de recuperação; handshake host → placa (o firmware precisa
  saber o setor); um ciclo de apagamento por execução no setor (irrelevante perto de ~100 mil).
  Flash sem setor em branco no fim → o teste é SKIP.

## Decisão

**Opção (c).** Em ordem de execução, o que o host faz numa execução v0.2:

1. **Diário pendente primeiro.** Se existe diário para o MAC desta placa (identidade, ADR-008),
   antes de qualquer suíte: `SPI_FLASH_MD5` do setor, e o host **só restaura o que prova ser
   dele** (refinamento de 2026-11-30, ver "Restauração pendente" abaixo): em branco → diário
   apagado; igual ao padrão do teste (`pattern_md5`) → `FLASH_BEGIN/DATA/END` com 4096 × `0xFF`,
   confere pelo MD5, apaga o diário; qualquer outro conteúdo → **não toca** no setor e mantém o
   diário. Vira o teste `flash/pending-restore` (spec `result-protocol.md` §8). Falhou → nenhum teste
   na placa roda.
2. Suítes da v0.1 pelo ROM, como hoje (ADR-009).
3. **Portões, todos dado, nunca `if chip`:** consentimento (PRD H3); *Secure Download Mode*
   (sem `MEM_*` → tudo o que roda na placa é SKIP com motivo); Secure Boot ou flash cifrada lidos
   do eFuse/`GET_SECURITY_INFO` → a imagem RAM ainda roda (não toca a flash), mas
   `flash/blank-sector-write` é SKIP ("flash encryption/secure boot enabled: no writes");
   tabela de capacidades diz qual imagem o chip usa (`full` ou `pure`).
4. Ainda no ROM: `SPI_FLASH_MD5` da região de comparação (spec §8) e busca do setor em branco, do
   fim da flash para trás, no máximo 64 setores.
5. **Diário gravado e sincronizado no disco** (`sync_all`) se houver setor; só então a carga.
6. **Carga da imagem RAM** com `load_elf_to_ram`. Pela ponte, `CHANGE_BAUDRATE` para 460 800
   durante a carga (volátil; se falhar, segue a 115 200) e volta a 115 200 para o console. Pela
   nativa o baud não existe no fio. O salto do `MEM_END` **não reseta o chip**: a porta nativa não
   re-enumera e o mesmo handle lê o console.
7. Console: protocolo do ADR-005 (`hello` → `run` com o setor → resultados → `done`).
8. **Pós-verificação** (só se o teste de escrita rodou): reset para o ROM, `SPI_FLASH_MD5` do setor
   = em branco → diário apagado; senão restaura (4096 × `0xFF`, confere pelo MD5). Aqui o host
   restaura **qualquer** conteúdo, inclusive um padrão pela metade: entre a busca do setor em branco
   e este reset para o ROM só rodou a nossa imagem RAM — o app do usuário não subiu. O código de
   recuperação roda em toda execução com escrita, então não é código morto.
9. Hard reset de volta à aplicação (ADR-009 §4). A RAM é descartada.

Ctrl+C: a flag de cancelamento (ADR-011 §5) não interrompe a janela de escrita; o host espera o
`test` de `flash/blank-sector-write` (teto: o timeout do teste) antes do reset. Uma restauração
(passos 1 e 8) também é janela de escrita e também não é interrompida. Só cabo puxado, falta de
energia ou o host morto deixam a janela aberta — e o diário cobre os três.

### Restauração pendente: só o que é provadamente nosso (2026-11-30)
Entre a interrupção e a próxima execução, **o app do usuário pode ter rodado** (a placa religada
dá boot normal) e a placa pode ter sido regravada (`idf.py flash`). Um setor que estava em branco
pode ser espaço livre de um sistema de arquivos (FAT, LittleFS, SPIFFS) ou de uma NVS no fim da
flash; se o app gravou nele depois da interrupção, apagar o setor apagaria **dado do usuário**. O
diário diz "eu sujei o setor X", não "o que está lá agora é sujeira minha". Por isso, na próxima
conexão, o host decide pelo conteúdo do setor, medido pelo `SPI_FLASH_MD5` do ROM (sem ler dados):

| Conteúdo do setor | Ação | `flash/pending-restore` |
|-------------------|------|-------------------------|
| em branco (`expected_md5`) | apaga o diário | `pass` "sector 0x… already blank" |
| exatamente o padrão do teste (`pattern_md5`) | restaura, confere, apaga o diário | `pass` "sector 0x… restored" |
| qualquer outro | **não toca**, mantém o diário | `fail` "sector 0x… changed since the interrupted run: left untouched (…)" |

- O padrão é determinístico (spec `result-protocol.md` §8: página par `0x55`, ímpar `0xAA`), então
  "igual ao padrão" é prova prática de que ninguém escreveu no setor depois de nós: qualquer gravação
  ou apagamento parcial muda o MD5.
- O caso "outro conteúdo" (interrupção no meio da programação, app do usuário que adotou o setor,
  placa regravada) pede decisão humana: a mensagem dá o endereço, diz que a ferramenta não apagou
  nada e aponta `--forget-restore <mac>`. O testador **nunca** apaga um setor nesse estado; se o
  usuário souber que o setor não é usado, apagar é decisão dele, com a ferramenta dele.
- Considerado e descartado: guardar também o MD5 de `[0, R)` para detectar placa regravada. A NVS
  padrão (`0x9000`) fica dentro de `[0, R)` e o app costuma gravá-la a cada boot: daria falso
  alarme justamente no caso normal, sem proteger nada que o MD5 do setor já não proteja.
- **Consentimento:** a restauração pendente roda em qualquer escolha da tela de consentimento,
  em `--no-tui` com ou sem `--yes` e com `--no-flash-write`. Não é escalada: ela só completa uma
  operação que o usuário já autorizou, devolve o setor ao estado em que ele o deixou, e só depois
  da prova acima. A tela de consentimento a anuncia (PRD H3) e o `--help` de `--no-flash-write` diz
  isso.
- **Portões valem também aqui:** Secure Download Mode (sem `SPI_FLASH_MD5`, não dá para provar),
  flash cifrada ou Secure Boot ligados depois da interrupção, chip detectado diferente do `target`
  do diário, setor fora da flash detectada ou fora dos últimos 256 KiB → `fail` com o motivo,
  setor intocado, diário mantido.
- **Diário ilegível** (JSON inválido, `journal_version` desconhecida, `mac` interno diferente do
  nome do arquivo, campo faltando): mesmo tratamento — `fail` "restore journal unreadable (<motivo>)",
  nada roda na placa, diário mantido. Nunca é apagado nem reescrito sozinho.

### Diário de restauração (formato do host, versionado)
Um arquivo JSON por placa, `<estado>/esp32-devkit-tester/restore/<mac sem ":">.json`, com
`journal_version: 1`, `mac`, `target`, `sector` (endereço), `len` (4096), `expected_md5` (MD5 de
4096 × `0xFF`), `pattern_md5` (MD5 do padrão do teste, para o diário continuar válido mesmo que o
padrão mude numa versão futura), `tool_version`, `created` (UTC). Nada da flash do usuário, nenhuma
porta (ADR-007).
`<estado>` vem do módulo `platform`: Windows `%LOCALAPPDATA%`; Linux `$XDG_STATE_HOME` ou
`~/.local/state`; macOS `~/Library/Application Support`. Sem crate nova (três ramos `#[cfg]` com
variáveis de ambiente). Não deu para gravar o diário → `flash/blank-sector-write` é SKIP ("cannot
record the restore journal"), nunca escrita sem diário.

### O que o firmware de teste promete (guardas)
- Imagem `APP_BUILD_TYPE_RAM` (completa onde couber; pura no ESP32), modo de flash **DIO**,
  `CONFIG_ESP_SYSTEM_PANIC_PRINT_HALT=y` (pânico para a CPU em vez de reiniciar para o app do
  usuário no meio do teste).
- `bootloader_flash_unlock()` substituído por uma versão que **só lê** o registrador de status (o
  `weak` do IDF permite): o firmware nunca escreve o status da flash.
- `esp_flash_write`/`esp_flash_erase_region` só em `dkt_flash`, só no endereço recebido no `run`,
  só depois de confirmar que o setor está em branco, e só se o endereço estiver alinhado a 4096 e
  dentro dos últimos 256 KiB da flash que o próprio driver detectou (defesa em profundidade: o
  firmware não confia só no host). Uma escrita por execução (o `run` repetido é ignorado). Nada de `nvs_*`, `esp_partition_write`,
  `esp_ota_*`, `esp_efuse_write_*`, `RTC_DATA_ATTR`/`RTC_NOINIT_ATTR`. Guarda de CI no estilo do
  `read_only.rs` sobre `firmware/components/`.

### ADR-009 revisitado: lista fechada da v0.2
Continua tudo o que o ADR-009 permite, e passa a ser permitido (todas as chamadas no módulo `probe`,
cada uma num lugar só, guardadas pelo teste que substitui `host/tests/read_only.rs`):

| Operação | Volátil? | Onde/limite |
|----------|----------|-------------|
| `MEM_BEGIN/DATA/END` (`load_elf_to_ram`) | sim (SRAM) | só a imagem do nosso manifesto, alvo = chip detectado |
| `SPI_FLASH_MD5` (`checksum_md5`) | — (leitura) | região de comparação e setores candidatos |
| `CHANGE_BAUDRATE` (`change_baud`) | sim | só pela ponte, só durante a carga |
| `WRITE_REG` no RTC WDT pela nativa | sim | só se a medição mostrar que o WDT dispara na carga: não disparou na C3 (#78); P4 na #90 |
| `WRITE_REG` de `FORCE_DOWNLOAD_BOOT` (P4) | sim | só a P4, antes do `MEM_END`: limpa o bit 2 de `0x5011_0008` (tabela `PRE_JUMP`, `probe/ram.rs`) |
| `FLASH_BEGIN/DATA/END` (`write_bin_to_flash`, sem stub) | **não** | só restauração: um setor do diário, 4096 × `0xFF` |

Continua **proibido**: o stub (`use_stub = false`, inclusive na restauração), `ERASE_*`,
`READ_FLASH`, qualquer escrita de eFuse, `FLASH_*` fora do setor do diário, `WRITE_REG` fora do
WDT e do RDID.

### Emenda de 2026-12-04: imagem por revisão de silício (ESP32-P4)
A P4 v3.x e a v0.x/v1.x vendem com o mesmo part number, mas o silício mudou tanto que o ESP-IDF
v5.5.2 não gera uma imagem que rode nas duas (`ESP32P4_SELECTS_REV_LESS_V3`; revisão mínima e
máxima gravadas na imagem; clock 400 × 360 MHz). "Uma imagem por chip" vira **uma imagem por
família de silício**, quando o chip tiver mais de uma:
- P4: `esp32p4` (v3.x, `sdkconfig.defaults.esp32p4`) e `esp32p4-rev1` (v0.x/v1.x, defaults
  próprios), as duas no CI.
- O host escolhe a imagem pela revisão lida no ROM (`rom/revision`) **antes** da carga e confere a
  faixa gravada na imagem; nunca carrega a imagem de outra família. Sem imagem para a revisão →
  `load/ram-image` SKIP "no test image for <chip> v<rev>" (fail closed, nada vai para a placa).
- O `hello` do firmware repete a faixa de revisões da imagem; divergência → `load/ram-image` `fail`.
- Pela USB nativa da P4 os watchdogs RTC e SWD não são resetados: a imagem (ou o host, por
  `WRITE_REG` volátil antes do salto, como o `disable_watchdogs` do esptool) os desliga; e o
  `FORCE_DOWNLOAD_BOOT` é limpo antes do reset final, para a placa voltar ao app. Os dois entram na
  lista de escritas voláteis quando o spike (#77/#78) disser qual dos dois lados faz.

## Opções descartadas (resumo)
- **(b) backup/restauro da flash inteira:** stub obrigatório, minutos por execução, janela de risco
  do tamanho da flash, dado sensível do usuário no disco, impossível em Secure Download Mode.
- **(a) pura, sem nenhum teste de escrita:** é o modo degradado de (c) e continua disponível
  (`--no-flash-write`, flash sem setor em branco, flash cifrada); como padrão deixaria a flash sem
  nenhum teste de programação, que é justamente o defeito de placa barata.
- **Escrever num setor com dados, guardando 4 KB no diário:** volta a pôr dado do usuário em disco
  e a restauração passa a depender do arquivo estar íntegro; o setor em branco não precisa disso.
- **Passar o setor ao firmware gravando-o na imagem (patch do ELF antes da carga):** dispensaria o
  handshake, mas acopla o host ao layout de símbolos do ELF; uma linha `run` é testável com
  fixture de texto.
- **Firmware escolhe o setor sozinho:** o diário precisa existir **antes** da escrita, então quem
  escolhe é quem grava o diário.

## Consequências
- O critério de hash do PRD vale por construção fora da janela de um setor, e dentro dela pelo
  diário. A prova continua manual com `esptool read_flash` (como no critério 4 da v0.1), agora
  também com interrupção provocada (build de injeção de falha, PRD §7).
- O March C- não cobre a SRAM ocupada pela imagem e pelo ROM: o relatório mostra bytes testados
  de bytes totais. Testar essa parte (imagem que se realoca ou teste pelo JTAG na v0.3) fica para
  depois.
- ESP32 original: imagem pura; testes de flash e PSRAM feitos pelo firmware são SKIP com motivo
  (os do ROM continuam). Tabela de capacidades ganha o campo `ram_image: full | pure` (ADR-004).
- **v0.4 (rádios) reabre esta decisão:** a pilha de Wi-Fi não cabe numa imagem RAM e a calibração
  do PHY grava NVS por padrão. Provável ADR novo lá.
- Plataformas (ADR-007): Windows, Linux e macOS iguais, exceto o diretório do diário (`platform`).
  No WSL2 o diário fica dentro do Linux do WSL: uma placa interrompida no Windows não é restaurada
  por um host rodando no WSL (e vice-versa); documentar quando a fase 2 começar. O salto do
  `MEM_END` sem reset é bom para o WSL2 (a nativa não cai); o reset da pós-verificação, não.
- Firmware não precisa de partição `scratch` nem de tabela de partições.

## A verificar (spikes do início do M2) — fechado na placa de desenvolvimento (#77, #78); por chip na #90
- Imagem RAM completa nas C3, C5, C6, S3 e P4 e pura no ESP32: tamanho (`idf.py size`), heap interno
  livre, e se Unity + suítes cabem. PSRAM inicializa num app RAM na S3 e na P4 (32 MB HEX).
- `load_elf_to_ram` do espflash carrega o ELF do IDF igual ao `esptool load_ram` do `.bin` (ponto de
  entrada, `.init_array`), nas 7 placas, pela ponte e pela nativa (a P4 só tem a nativa).
- Tempo de carga a 115 200, 460 800 (CH340K, CH343, CH9102) e pela nativa; velocidade do
  `SPI_FLASH_MD5` do ROM por MB em cada chip (define o tamanho da região de comparação).
- Se o RTC WDT do ROM dispara durante a carga pela porta nativa (C3/C5/C6/S3/P4), e o SWD na P4.
- Formato da resposta do `SPI_FLASH_MD5` do ROM (32 caracteres hex) no `checksum_md5` do espflash
  4.5.0.
- Que o console USB-Serial/JTAG do app RAM continua no mesmo handle depois do salto (sem
  re-enumerar) no Windows.

### O que o spike do firmware (#77, 2026-12-07) respondeu
Na placa de desenvolvimento (H2 v0.1, pela ponte) e no código do IDF v5.5.2; números em
`hardware.md`, "Imagem de teste na RAM". Os outros chips na placa ficam na #90.
- **Cabe e sobe:** imagem RAM completa de 154 KB na H2 (a menor SRAM da bancada), 156 KiB de heap
  interno livre no `app_main`, 56 ms do salto ao `app_main`. Os 8 builds (7 alvos + P4 v0.x/v1.x)
  compilam no CI, que confere tipo de app, faixa de revisões e a guarda da flash.
- **Guarda da flash confirmada:** o startup do app RAM chama `bootloader_flash_unlock()` (o
  `.map` mostra a chamada em `cpu_start.c.obj` e `bootloader_flash_config_<chip>.c.obj`); a versão
  forte de `firmware/main/dkt_flash_guard.c` substitui a `weak` do IDF, só lê SR1/SR2 e o CI
  reprova o build em que o linker ficar com a do IDF.
- **Watchdogs dentro da imagem: resolvidos pelo IDF.** O `bootloader_init()` do app RAM liga a
  alimentação automática do SWD (`bootloader_super_wdt_auto_feed()`) e o `init_disable_rtc_wdt`
  (`startup_funcs.c`) desliga o RTC WDT. Continua aberto o WDT **durante a carga**, antes do salto
  (host, #78).
- **Achado: tamanho da flash.** Sem bootloader, o driver de flash usa o tamanho do cabeçalho da
  imagem (2 MB) mesmo com 4 MB detectados, e recusa endereços acima dele. Os testes de flash (#86,
  #89) usam `esp_flash_get_physical_size()`; a escolha entre corrigir o tamanho do driver e gerar a
  imagem com o maior tamanho fica para a #86.
- **Risco: P4 v3.x.** O CI da própria Espressif pula o app RAM na P4 rev3 (`temp_skip_ci`, IDF-14370,
  `tools/test_apps/system/ram_loadable_app`). Compila aqui; rodar é a primeira coisa da P4 na #90.
- **Questão aberta para a #84: modo da PSRAM da S3.** A imagem liga PSRAM octal (a S3 da bancada é
  S3R8); placas S3 com PSRAM quad (S3R2, módulos N8R2) não seriam iniciadas por ela. Uma imagem
  por modo, escolhida pelo eFuse da PSRAM, é o candidato.
- **Carga a 115 200 é lenta:** 174 KB em 13,5–15,4 s na H2 pela CH343. A troca de baud (#78) é o
  que leva a meta de tempo do PRD (≤ 30 s) ao alcance.

### O que o spike do host (#78, 2026-12-08) respondeu
Na placa de desenvolvimento (C3 v0.4 do esp32-logcat, pela ponte CH340K e pela nativa) com o
exemplo `host/examples/load_ram.rs`, e repetido na C6 v0.2 (CH343 e nativa: 3,22 s a 460 800,
0,39 s pela nativa, MD5 1,89 s/MiB, sem WDT nem re-enumeração); números em `hardware.md`, "Carga
pelo host". Os outros chips ficam na #90.
- **`load_elf_to_ram` do espflash 4.5.0, sem stub, sobe o ELF do IDF** como o `esptool load_ram`
  sobe o `.bin`: ponto de entrada e `.init_array` certos, `app_main` 52–56 ms depois do salto. O
  espflash manda uma seção do ELF por `MEM_BEGIN` (5 na C3).
- **Tempos da carga (~168 KiB):** 13,3 s a 115 200; 3,5 s a 460 800 (a CH340K aguenta); 0,76 s
  pela nativa. A volta automática funciona: 3 000 000 pedido → timeout → reconexão ao ROM →
  115 200 (+3,4 s). Depois do salto o host só muda o divisor local para 115 200; os primeiros bytes
  do console a 460 800 são lixo (a imagem fala antes de reprogramar a UART).
- **`SPI_FLASH_MD5`:** resposta de 16 bytes decodificada certo pelo `checksum_md5` (conferida com
  `esptool read_flash`); 3,46 s/MiB na C3. `R = 1 MiB` cabe na meta de tempo; a velocidade por chip
  sai da #90.
- **RTC WDT na nativa:** não disparou na C3, nem na carga nem em 15 s de imagem rodando; o
  `WRITE_REG` do WDT não entrou. A P4 (onde o esptool desliga RTC WDT e SWD pela nativa) fica na
  #90.
- **Nativa no salto:** não re-enumera no Windows; o mesmo handle lê o console.
- **`FORCE_DOWNLOAD_BOOT` da P4 (emenda de 2026-12-04): o host limpa, antes do salto.** O
  `hard_reset` do esptool `master` limpa o bit 2 de `LP_SYSTEM_REG_SYS_CTRL_REG` (`0x5011_0008`)
  porque o reset pelo USB-Serial/JTAG é só um reset de núcleo e não o limpa. Depois do `MEM_END` o
  ROM não existe para receber `WRITE_REG`, então a escrita vai antes da carga: é volátil e nada a
  liga de novo até o reset final. Conferir na P4 na #90.
- **Escolha da imagem:** `host/src/image.rs` lê `IDF_TARGET` e `ESP_REV_MIN/MAX_FULL` do
  `config/sdkconfig.json` de cada `build-<alvo>[-*]`, escolhe a única que cobre a revisão e
  devolve "no test image for <chip> v<rev>" quando nenhuma cobre; o `load_ram` do probe confere de
  novo alvo e faixa (defesa em profundidade).
