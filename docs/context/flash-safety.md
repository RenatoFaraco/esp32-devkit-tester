# Caso de segurança da flash — "a placa sai como entrou"

> Status: **v0.2 (M2)** · Este documento **não cria regra**: junta num lugar só as garantias que
> já estão decididas (ADR-003, ADR-009, ADR-012, PRD v0.2, spec `result-protocol.md`), o controle
> que impõe cada uma e a evidência que prova. Regra nova ou mudada entra primeiro no ADR/PRD/spec
> de origem e depois aqui, no mesmo PR. Divergência entre este arquivo e a fonte: vale a fonte, e o
> erro é corrigido aqui.

## 1. Do que estamos protegendo

| Ativo | Por que importa | Onde a regra nasce |
|-------|-----------------|--------------------|
| Conteúdo da flash do usuário (bootloader, partições, app, NVS, sistemas de arquivos) | É o firmware e os dados dele; perder é o pior defeito possível de um testador | PRD v0.2 §2.1 (requisito do dono) |
| eFuses | Fusível: 0 → 1 sem volta; um bit errado pode inutilizar a placa (Secure Boot, JTAG desligado) | ADR-003 §4 |
| Registrador de status da flash (bits de proteção, QE) | Não volátil; mudar altera o boot do app do usuário | ADR-012 (guardas do firmware) |
| Dados do usuário fora da placa | O testador não deve virar um coletor de firmware ou senha de Wi-Fi | ADR-012 (opção b descartada), ADR-008 |

**Fontes de dano consideradas:** bug do host; bug do firmware de teste; resposta malformada ou
corrompida da placa (a placa é entrada não confiável); interrupção (cabo puxado, falta de energia,
host morto, Ctrl+C); o app do usuário rodando entre uma interrupção e a próxima execução; a placa
regravada pelo usuário nesse intervalo; o mesmo host rodando em outro PC. Fora do escopo: alguém
com acesso USB à placa agindo de má-fé (não há autenticação no fio, `SECURITY.md`).

## 2. Invariantes

Cada linha: a garantia, de onde vem, o que a impõe no código e o que prova. "Guarda" = teste
automático no CI; "Critério" = critério de aceite do PRD v0.2 §7, feito na bancada.

| # | Invariante | Fonte | Controle | Evidência |
|---|-----------|-------|----------|-----------|
| S1 | eFuse nunca é escrito. | ADR-003 §4 | Nenhuma chamada de escrita de eFuse no host (lista fechada) nem no firmware (`esp_efuse_write_*` proibido) | Guarda H7 (host) e F7 (firmware) |
| S2 | O firmware de teste nunca vai para a flash: só para a SRAM, pelos `MEM_*` do ROM, sem stub. | ADR-012 (decisão), ADR-009 | `load_elf_to_ram` é a única carga; `use_stub = false` em toda conexão | Guarda H7; critério 3 (hash idêntico) |
| S3 | A única escrita possível na flash é um setor de 4 KiB que o host provou estar todo `0xFF`, nos últimos 256 KiB. | ADR-012 passo 4; spec §8 | Host: busca pelo `SPI_FLASH_MD5` do ROM (sem ler dados). Firmware: confere em branco de novo e **revalida** alinhamento e limites contra a flash que ele mesmo detectou | Guarda F7; critério 7 (setor fora dos limites); critério 3 |
| S4 | Nenhuma escrita sem diário gravado e sincronizado no disco antes. | ADR-012 passo 5 | `sync_all` antes do `run` com setor; sem diário → `run flash-sector=none` e o teste SKIP "cannot record the restore journal" | Testes da máquina de estados (#88) |
| S5 | Nenhuma escrita sem consentimento explícito da execução atual. | ADR-003 §2; PRD H3 | Tela de consentimento (TUI) ou `--yes` (`--no-tui`); escopo = uma execução, uma placa, nunca persistido | Critério 7 |
| S6 | Depois de toda execução que escreveu, o setor é conferido pelo ROM e restaurado se preciso, antes do hard reset. | ADR-012 passo 8 | Pós-verificação pelo `SPI_FLASH_MD5`; restauração com `FLASH_BEGIN/DATA/END` sem stub, só no setor do diário | Critérios 3 e 4 |
| S7 | Interrupção não deixa a placa diferente: o diário pendente é resolvido antes de tudo na próxima conexão daquela placa. | PRD §2.1; ADR-012 passo 1 | `flash/pending-restore` primeiro; se falha, nada mais roda na placa | Critérios 4, 5 e 6 |
| S8 | **O host só restaura o que prova ser dele:** na próxima conexão, restaura o setor apenas se ele estiver em branco ou for exatamente o padrão do teste; qualquer outro conteúdo fica intocado. | ADR-012, "Restauração pendente" (2026-11-30) | Decisão pelo MD5 do setor contra `expected_md5` e `pattern_md5` do diário | Critério 4b; testes da máquina de estados (#88) |
| S9 | Na dúvida, não escreve (*fail closed*): diário ilegível, chip diferente do diário, setor fora da flash, Secure Download Mode, flash cifrada ou Secure Boot. | ADR-012 (portões e "Restauração pendente") | Cada caso vira `fail`/`skip` com motivo; nenhum caminho de escrita como alternativa | Critério 4b; testes de fixture (#87, #88) |
| S10 | Ctrl+C não abre uma janela de escrita: o host espera o fim do teste de escrita ou da restauração antes de sair. | ADR-012 (Ctrl+C) | Flag de cancelamento (ADR-011 §5) ignorada dentro da janela | Critério 6 |
| S11 | O firmware nunca escreve o registrador de status da flash, NVS, partição, OTA nem RTC. | ADR-012 (guardas) | `bootloader_flash_unlock()` substituído por versão que só lê; DIO; lista de chamadas proibidas | Guarda F7 |
| S12 | Nenhum dado da flash do usuário sai da placa nem fica no disco; nenhuma porta no diário. | ADR-012 (diário); ADR-007 | Diário só com endereço, tamanho, MD5 conhecidos, MAC, alvo, versão, data | Revisão do formato; teste de serialização do diário |
| S13 | Bytes da placa nunca viram comando: só um registro `@DKT1` com CRC válido conta; `run` repetido é ignorado; uma escrita por execução. | ADR-005; spec §5–§7 | Parser puro com CRC-16; o setor vai da placa para o host só como `read` informativo, nunca como entrada de escrita | Testes do parser (#79), propriedade com bytes aleatórios |
| S14 | Resultado de escrita nunca é `pass` sem restauração conferida; falha de restauração é impossível de confundir com sucesso. | ADR-012 passo 8; PRD H4 | `blank-sector-write` só `pass` depois da pós-verificação; rodapé "✕ flash NOT restored"; código de saída 1 | Critério 4; teste de renderização (#88) |

## 3. Máquina de estados do diário (uma placa, um setor)

```
                 (nenhum diário)
                        │ setor em branco achado, consentimento "all", sem portão
                        ▼
                    ARMADO ── diário gravado + sync_all; só agora a carga e o `run`
                        │
     ┌──────────────────┼───────────────────────────────┐
     │ execução termina │ interrupção (cabo, energia,   │
     │ normalmente      │ host morto)                   │
     ▼                  ▼                               │
 PÓS-VERIFICAÇÃO    PENDENTE ── próxima conexão da placa (MAC), antes de tudo
 (mesma sessão:         │
  só a nossa imagem     ├─ setor em branco ──────────────▶ LIMPO (diário apagado)
  rodou)                ├─ setor = padrão do teste ──────▶ restaura ─▶ confere ─▶ LIMPO
     │                  └─ outro conteúdo / diário ilegível /
     │                     portão / chip ou setor incoerente ─▶ RECUSADO
     ├─ em branco ───────▶ LIMPO                               (setor intocado, diário mantido,
     └─ qualquer outro ──▶ restaura ─▶ confere                  nada roda na placa, decisão
                              ├─ ok ─▶ LIMPO                     do usuário: --forget-restore)
                              └─ falhou ─▶ PENDENTE + "✕ flash NOT restored"
```

- A diferença entre pós-verificação e pendente é **quem pode ter rodado desde a escrita**: na
  pós-verificação, só a nossa imagem RAM (o reset volta direto ao ROM), então qualquer conteúdo do
  setor é nosso e restaurar é seguro; num diário pendente, o app do usuário pode ter rodado.
- `RECUSADO` não é um estado gravado: é o diário pendente que continua lá, com o motivo no relatório
  a cada execução, até o usuário resolver.
- `LIMPO` é o único estado em que o diário é apagado, e só depois de um MD5 do setor igual ao de
  4096 × `0xFF`.

## 4. Cenários de falha

O comportamento esperado de cada cenário da pauta de revisão (2026-11-30) e onde ele é provado.

| Cenário | Comportamento | Prova |
|---------|---------------|-------|
| Usuário não autorizou (TUI "[n]", `--no-tui` sem `--yes`) | Nada além do ROM; testes da placa `skip` "needs confirmation (TUI) or --yes"; nenhum diário | Critério 7 |
| Autorização de outra execução ou outra placa | Não existe: consentimento não é persistido | PRD H3; revisão de código (#83) |
| "Só RAM" (`[r]`, `--no-flash-write`) | Imagem roda, `run flash-sector=none`, só o teste de escrita `skip` | Critério 7 |
| Flash sem setor em branco nos últimos 256 KiB | `blank-sector-write` `skip` "no blank 4 KiB sector in the last 256 KiB" | Teste de fixture (#88) |
| Tamanho ou JEDEC da flash ilegível | `flash/jedec-id` `fail` → nenhuma busca de setor; `blank-sector-write` `skip` "flash size unknown (flash/jedec-id failed)", `read-crosscheck` `skip` | spec §8 |
| Chip não identificado | Nada carrega (o alvo da imagem vem do chip detectado) | spec §7 (`hello target=`) |
| Setor desalinhado ou fora dos limites no `run` (bug do host) | Firmware não escreve; `fail` "outside the last 256 KiB" | Critério 7 (build de teste) |
| Escrita direta fora do fluxo | Não há caminho: `FLASH_*` só na restauração, num arquivo só do `probe` | Guarda H7 |
| Registro corrompido, CRC inválido, protocolo incompleto | Registro ignorado e contado; teste `fail` "no valid result line" | Critério 8; spec §7 |
| `run` duplicado ou replay | Firmware ignora o segundo `run`; uma escrita por execução | spec §6; teste Unity (#80) |
| Desconexão durante a carga ou os testes de RAM | Nada a restaurar; `fail` + `not run` | Critério 5 |
| Desconexão durante a programação ou o apagamento | Diário fica PENDENTE; próxima execução: padrão completo → restaura; padrão pela metade → RECUSADO | Critérios 4, 4b e 5 |
| Reset ou falta de energia antes da restauração | Igual à desconexão | Critério 5 |
| App do usuário gravou no setor depois da interrupção, ou placa regravada | RECUSADO: setor intocado, decisão do usuário | Critério 4b |
| Diário corrompido, de versão desconhecida, de outro chip | RECUSADO com o motivo; diário intocado | Critério 4b; #88 |
| Falha na restauração ou na conferência depois dela | `fail` "restore did not verify"; diário mantido; rodapé "✕ flash NOT restored"; código 1 | #88 (injeção de falha no `Probe` falso) |
| Secure Download Mode, flash cifrada, Secure Boot | Sem escrita, sem restauração; `skip`/`fail` com motivo | #87 |
| Ctrl+C dentro da janela de escrita | Espera o fim do teste ou da restauração, depois sai (código 2) | Critério 6 |
| Placa interrompida que vai para outro PC | O outro PC não conhece o diário; o setor sujo não está em branco, então ele usa outro setor (ou SKIP); nenhuma escrita a mais no setor sujo | Risco residual (§5) |

## 5. Riscos residuais (aceitos e ditos ao usuário)

- **Interrompida e nunca mais ligada neste PC:** o setor fica com o padrão (ou meio padrão) até a
  placa voltar. Janela: centenas de ms por execução. Aviso na tela inicial; manual §6.
- **Interrupção no meio da programação:** o setor fica num estado que o host não consegue provar
  que é dele; a ferramenta recusa e pede decisão humana em vez de apagar. Trocamos automação por
  segurança de propósito.
- **App do usuário que lê um setor livre e se confunde com o padrão** antes de a restauração
  acontecer: o mesmo que uma interrupção de energia durante uma gravação do próprio app; documentar
  no manual da v0.2.
- **Diário no Windows e host no WSL2** (ou vice-versa) não se veem: ADR-012, consequências.
- **Revisão do IDF:** o startup do app RAM pode passar a escrever algo na flash numa versão nova; a
  guarda é revisar `bootloader_flash_unlock` e o caminho do `esp_flash` a cada troca do IDF (ADR-001).

## 6. Evidência de release

Antes da tag `v0.2.0` (`milestone-checker`): as linhas S1–S14 com a evidência verde ou registrada
em `hardware.md`, os critérios 3, 4, 4b, 5, 6 e 7 do PRD com os hashes anotados, e o manual §6
reescrito com o que a v0.2 escreve, quando, e como recusar.
