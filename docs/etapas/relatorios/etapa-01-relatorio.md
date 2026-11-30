# Etapa 1 (M1 + M0): relatório da sessão de implementação

Branches publicados (só push, sem PR, sem merge, sem tag):
- `hotfix/1.4.3` = `6a1274c` (a partir de `a93cea3`)
- `release/2.0` = `441769f` (a partir do `hotfix/1.4.3`)

CI por dispatch (o job `release` do macos.yml só roda em evento `release` ou tag `v*`; nos dois runs foi `skipped`):
- hotfix: macOS 46116641532 ✔ (rustc 1.100.1 do `stable`, 94 testes), Linux 46116643897 ✔ (build e shots)
- release/2.0: macOS 46120610940 ✔ (rustc 1.100.0 fixo, 96 testes em debug e em release), Linux 46120613523 ✔ (build, shots, deny advisories e deny bans/licenses/sources)

Suíte local (Windows 11, rustc 1.100.0):
- hotfix: Windows 130/130 (debug e release); clippy sem aviso novo (Windows 59→59, Mac 42→41); WSL 91/91 (debug e release)
- release/2.0: Windows 132/132; clippy sem aviso novo; WSL 93/93

Revisão por Workflow (4 revisores e até 3 verificadores que tentam refutar cada achado):
- hotfix: 8 achados; 7 confirmados (5 sem os repetidos), todos corrigidos; 1 descartado
- M0: 11 achados; 7 confirmados (5 sem os repetidos), corrigidos; 4 descartados, e um deles (doc) corrigido mesmo assim

Detalhes por área: `docs/historico/*.md` em cada branch.
