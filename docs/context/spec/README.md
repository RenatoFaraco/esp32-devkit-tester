# Specs — contratos no fio

Tudo o que passa pelo cabo entre o host e a placa, para todas as implementações.

| Spec | Desde | Status |
|------|-------|--------|
| [`report-json.md`](report-json.md) | v0.1 | **corrente** — schema v1 do `--json` (ADR-010, aceita; implementada na `v0.1.0`); a v0.2 só soma suítes e testes (aditivo) |
| [`result-protocol.md`](result-protocol.md) | v0.2 | **proposta** — protocolo `@DKT1` entre o firmware de teste (imagem RAM) e o host: gramática, CRC, handshake, timeouts, lixo e o catálogo da v0.2 (ADR-005 revisto, ADR-012) |

No fio, a v0.1 não tem spec própria: fala o protocolo do ROM bootloader da Espressif
(documentado pela Espressif e implementado pelo espflash). A v0.2 continua usando o ROM para
identificar, carregar a imagem na RAM e conferir a flash (`SPI_FLASH_MD5`); o que é nosso no fio
começa quando a imagem assume a CPU, e está no `result-protocol.md`. O `report-json.md` é a exceção
da pasta: não é contrato host ↔ placa, e sim host ↔ quem consome o `--json` (scripts, CI), com
`schema_version` (ADR-010).

O diário de restauração (ADR-012) é formato interno do host, versionado (`journal_version`), e está
descrito no próprio ADR, não aqui: não passa pelo fio nem é lido por terceiros.
