# ADR-005: Resultados dos testes na placa em linhas ASCII próprias, sobre Unity
- Status: aceita (revista e aceita em 2026-11-29, no início da v0.2)
- Data: 2026-11-26 · revisão: 2026-11-29

## Contexto
Os testes on-target (v0.2) usam Unity, que imprime `arquivo:linha:teste:PASS|FAIL:msg`. O host
precisa de mais que isso — suíte, duração, SKIP com motivo, valor lido, versão do firmware, fim da
execução — e precisa separar os resultados do log do ROM e do IDF que saem na mesma serial.

Do lado do hardware e do fio:
- O console é a UART0 (pela ponte) ou o USB-Serial/JTAG (pela nativa). Na mesma linha física saem o
  banner do ROM (`ESP-ROM:…`, `rst:0x…`, `boot:…`), o log do IDF (`I (123) TAG: …`) e o que nós
  imprimirmos. Um reset no meio corta uma linha e emenda o banner do ROM nela.
- `stdout` no newlib tem trava por `FILE`: uma única chamada `fwrite` de uma linha inteira não é
  intercalada por outro `printf`/`ESP_LOGx`. O `ESP_EARLY_LOGx` (`esp_rom_printf`) não usa a trava,
  mas só roda no startup, antes do emissor.
- O ADR-012 exige um sentido **host → placa** (o host diz ao firmware qual setor pode escrever, e
  só depois de gravar o diário), e o host precisa ver o começo do console sem perder linhas.

## Decisão
1. **Uma linha por registro, prefixo com a versão maior: `@DKT1 `.** ASCII imprimível, terminada em
   LF (CRLF aceito), no máximo 255 bytes sem o terminador. Linha sem o prefixo é log: o host guarda
   numa janela limitada, sanitizada, e nunca a interpreta.
2. **Pares `chave=valor` sem espaço**, valores com escape `%HH` (espaço, `%` e tudo fora de
   `0x21`–`0x7E`). Dá para validar byte a byte e a ordem das chaves não importa.
3. **CRC-16/CCITT-FALSE no fim da linha (` *XXXX`).** Detecta linha cortada por reset, emenda com
   o banner do ROM e byte trocado numa ponte em baud alto. O host procura o **último** `@DKT1 ` da
   linha, então um registro emendado depois de lixo ainda é aceito se o CRC bater.
4. **Handshake:** o firmware repete `hello` até receber `run` do host (mesma gramática, mesmo CRC);
   nada de teste antes disso. Resolve linhas perdidas no salto do `MEM_END`/troca de baud e o
   parâmetro do setor de escrita.
5. **Registros:** `hello`, `begin` (suíte, com a lista dos testes que vai rodar), `start`, `test`
   (estado `pass`/`fail`/`skip`, duração medida na placa, `read`, `msg`), `end`, `done`, `abort`.
   **A placa manda fatos, o host decide:** onde houver comparação com a tabela de capacidades ou com
   o eFuse, o firmware só relata o valor (`read`) e o host aplica a regra do catálogo, podendo
   transformar `pass` em `fail` ou anotar um achado (ADR-010 §2).
6. Unity continua sendo o framework de asserções dentro do firmware; o que ele imprime é log, não
   contrato. O emissor `dkt_report` traduz o resultado de cada teste num registro `test`.
7. Gramática exata, limites, timeouts e o que o host faz com lixo: `spec/result-protocol.md`
   (versão 1). Mudança aditiva (registro ou chave nova) mantém `@DKT1`; qualquer outra vira `@DKT2`.

## Opções descartadas
- **Parse da saída padrão do Unity:** sem duração, sem SKIP com motivo, sem valor lido, sem fim de
  execução; e o formato muda com a configuração do Unity.
- **JSON por linha:** o host já sabe validar JSON, mas no firmware é mais caro (escape, aninhamento)
  e uma linha JSON cortada por reset é indistinguível de uma válida truncada sem um CRC por fora —
  que é o que o formato escolhido já tem, mais simples.
- **Binário com SLIP/COBS:** robusto, mas ilegível num monitor serial comum; perde a vantagem de o
  dono ler o log da placa e ver os resultados no meio.
- **`pytest-embedded` da Espressif:** exige Python no PC; contraria o binário único (ADR-002).
- **Posicional (`@DKT1 test memory/sram march_c ok 88`, a proposta original):** mais curto, mas
  campo novo quebra a posição dos outros e a mensagem com espaço só pode ser o último.

## Consequências
- O host ganha um parser puro (bytes → registros), testado sem placa com fixtures de bytes reais
  capturados de cada placa (CONVENTIONS §6), incluindo o banner do ROM e CRLF.
- O firmware precisa de leitura do console (driver da UART0 ou do USB-Serial/JTAG instalado) para
  receber o `run`.
- Plataformas: nenhuma diferença; o protocolo é o mesmo pela ponte e pela nativa, em Windows,
  Linux e macOS.
