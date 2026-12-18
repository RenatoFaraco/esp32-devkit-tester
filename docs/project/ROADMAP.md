# Roadmap — esp32-devkit-tester

> Escopo e critérios → `docs/context/prd/` · Placas → `docs/context/hardware.md`
> 🖥️ = roda sem hardware · 🔌 = precisa de placa · um marco = uma versão = um PRD

Cada marco termina com: CI verde, tag, `CHANGELOG.md` atualizado e este arquivo marcado.

## M0 · Fundação 🖥️ — `v0.0.1`
- [x] Repositório no GitHub (nome, descrição, tópicos e social preview conforme `GITHUB.md`)
- [x] `scripts/github_bootstrap.py`: labels, milestones M0…M5 e issues do M1 (idempotente,
      dry run por padrão, `--apply` para criar), como no esp32-logcat
- [x] Templates de issue e PR (`.github/`), incluindo "board bring-up"
- [x] `host/`: workspace Cargo, crate `esp32-devkit-tester`, binário `devkit-tester` que abre
      a tela "Press any key" e sai com `q`
- [x] `firmware/`: projeto ESP-IDF "hello" que compila para os 4 alvos da bancada (ESP32, C3, C6, S3;
      C5 e P4 entram no bring-up do M1 quando as placas chegarem); versão do
      IDF fixada; ADR-001 aceita ou revista
- [x] Módulo `platform` no host: único lugar com `cfg` de SO; detecta WSL1/WSL2 sem comportamento
      especial (ponto de extensão para WSL/Linux/macOS, ADR-007)
- [x] CI: fmt + clippy + test do host (Windows e Linux, ADR-007); build do firmware na matriz de alvos
      (imagem `espressif/idf`)
- [x] Comandos exatos de build/teste escritos no `CLAUDE.md` e no `test-runner`; instruções de
      ambiente para o usuário em PowerShell (ESP-IDF ativado, `cargo`)
- **Pronto quando:** CI verde num push. ✅ Entregue em `v0.0.1` (2026-11-26).

## M1 · Identificar 🖥️🔌 — `v0.1.0` · [PRD](../context/prd/v0.1-identify.md)
- [x] Enumeração e classificação de portas por VID:PID; agrupamento por placa (H2)
- [x] Entrar no ROM e sincronizar em cada porta (H3); fallback para a próxima porta que sincroniza
- [x] Tabela de capacidades por chip com fontes (ADR-004)
- [x] Probe: chip, revisão, MAC, eFuses, flash, PSRAM declarada (H4) e registradores (H5)
- [x] Modelo do relatório + renderização estilo Jest (H6) e painel "Board" (H7)
- [x] `--no-tui`, `--json`, código de saída (H8); erros sem panic (H9)
- [x] Bring-up das 4 placas da bancada (ESP32, C3, C6, S3) registrado em `hardware.md`; C5, P4 e
      H2 passam para a `v0.1.1` (milestone "v0.1.1 · More chips"), quando as placas chegarem
- [x] Manual de uso (pt-BR + en) com imagens de sessões reais da bancada
- **Pronto quando:** critérios 1–5 do PRD v0.1 → **release `v0.1.0`**. ✅ Entregue em `v0.1.0`
  (2026-11-29).

## Mais chips 🔌 — uma release de correção por chip, quando a placa chegar
- [x] **ESP32-C5** (#28) — `v0.1.1` (milestone "v0.1.1 · ESP32-C5"): parte 1 (`esptool`, fixture),
      parte 2 (`devkit-tester` igual ao `esptool`), alvo na matriz de build do firmware. ✅ 2026-12-02
- [x] **ESP32-P4** (#31) — `v0.1.2` (milestone "v0.1.2 · ESP32-P4"): mesma lista, mais o
      `sdkconfig.defaults.esp32p4` para silício v3.x. ✅ 2026-12-04
- [x] **ESP32-P4 sem SKIP** — `v0.1.3` (milestone "v0.1.3 · ESP32-P4 fixes"): flash "none" pelo
      datasheet, código de PSRAM adotado da bancada, energia da flash por revisão, dica da placa
      só-OTG, #96. A P4 entra nos critérios da v0.2. ✅ 2026-12-04
- [x] **ESP32-H2** (#100) — `v0.1.4` (milestone "v0.1.4 · ESP32-H2"): mesma lista; códigos de flash
      do eFuse pelo esptool `master` (sem "unknown size"); uma imagem cobre o silício v0.x/v1.x.
      ✅ 2026-12-06
- **Pronto quando (cada chip):** critério 1 do PRD v0.1 vale também para ele → release.

## M2 · Testes na placa 🔌 — `v0.2.0` · [PRD](../context/prd/v0.2-on-target-tests.md)
Firmware de teste só na RAM, pelo ROM e sem stub; um setor em branco como único ponto de escrita
(ADR-012). Protocolo `@DKT1` (ADR-005, [`result-protocol.md`](../context/spec/result-protocol.md)).
- [x] ADR-012, ADR-005 revisto, spec do protocolo e PRD detalhado
- [x] Caso de segurança da flash, ADR-012 endurecido (restaurar só o que é provadamente nosso) e
      matriz de compatibilidade por chip; README revisto
- [x] Spikes: imagem RAM nos 7 alvos (fw) e carga/MD5/baud pelo ROM no espflash (host) — #77, #78 (por chip na #90)
- [x] Protocolo: parser `@DKT1` no host (#79); emissor `dkt_report` no firmware (#80)
- [x] Sessão na placa: carga, console, handshake e `load/ram-image` no relatório e no `--json` (#81);
      `--yes` e `--firmware-dir` só na linha de comando
- [x] Catálogo v0.2 (`mem`, `cpu`, `clock`, `flash`) e regras do host no runner/report e no `--json` (#82).
      Cada teste entra no plano do host junto com a suíte dele no firmware: a lista
      `FIRMWARE_SUITES` (`host/src/runner/firmware.rs`) está vazia, e cada #84–#86 liga a sua
- [x] Consentimento na TUI (tudo / só RAM / só ROM), `--no-flash-write`, progresso (#83). A tela
      monta passos e teclas a partir do plano: "write ONE blank sector" e `r` só aparecem quando
      `flash/blank-sector-write` estiver no `FIRMWARE_SUITES` (#86/#89)
- [ ] Suítes `mem` (SRAM/PSRAM March C-), `cpu`, `clock`; flash só leitura
- [ ] Portões de segurança (SDM, Secure Boot, flash cifrada) e campo `ram_image` na tabela
- [ ] Diário de restauração, restauração pendente, `--forget-restore`; teste de escrita no setor
      em branco com injeção de falha
- [ ] Recuperar a USB-Serial/JTAG travada pelo reset EN da ponte (#73)
- [ ] Bancada: critérios do PRD v0.2 nos 7 chips em `hardware.md` (issue única, #90); manual,
      `CHANGELOG.md`
- **Pronto quando:** critérios de aceite do PRD v0.2 → **release `v0.2.0`**.

## M3 · JTAG 🔌 — `v0.3.0` · [PRD](../context/prd/v0.3-jtag.md)
Detalhar quando o PRD virar corrente (ADR-006 primeiro).

## M4 · Rádios e periféricos 🔌 — `v0.4.0` · [PRD](../context/prd/v0.4-radios-peripherals.md)

## M5 · Release 🖥️ — `v1.0.0` · [PRD](../context/prd/v1.0-release.md)

## Depois da v1.0 — outras plataformas (ADR-007)
- **WSL2:** guia do `usbipd-win` (`bind`, `attach --auto-attach`), reconexão quando a porta muda
  de `ttyACMx`, comportamento no reset do USB-Serial/JTAG, JTAG pelo usbip; PRD próprio quando
  começar.
- **Linux nativo:** regras `udev`, pacote/binário validado.
- **macOS:** nomes `/dev/cu.*`, assinatura do binário.
