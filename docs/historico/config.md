# Histórico: config

## 1.4.3 (branch `hotfix/1.4.3`, etapa 1)

**PR-12 `fix(config): config com erro não apaga mais as preferências`** (B4, B5, B6)

**Antes:** um `config.toml` que não abria (erro de digitação, ou um valor que
só uma versão mais nova conhece) virava os padrões calado, e a próxima
gravação apagava as preferências. O `save()` usava `fs::write`, que trunca o
arquivo antes de gravar, e a migração gravava antes do `sanitize()`.

**Formato:** o mesmo TOML de sempre, `version = 5`. Nenhum campo novo.

**Carga (`Config::load` → `load_from`):**
1. `toml::from_str::<Config>`. Deu certo: acabou.
2. Senão, o arquivo lido de fato (o atual ou o do nome antigo do app) é
   **copiado** para `config.toml.bad`, sem sobrescrever um que já existe
   (`.bad.1` … `.bad.5`; com as seis vagas ocupadas, não copia e registra).
3. O texto é lido como `toml::Table`. Com erro de sintaxe: os padrões.
4. As chaves entram uma a uma (`try_into::<Config>` com `clone()` por
   tentativa). Uma tabela que não serve inteira, como `[lyrics]`, fica com as
   chaves dela que servem. As que caem vão para o log (`TASKBEAT_LOG`).
5. **Não grava** depois de uma carga tolerante: a variante desconhecida não é
   regravada por cima. A próxima gravação é a da próxima mudança da pessoa.
6. `sanitize()` antes de qualquer gravação (B5); `sensitivity_db` NaN ou
   infinito volta a 0 (B6). `lyrics.free_x`/`free_y` já tinham `is_finite`.

**Compatibilidade e downgrade:**
- **1.4.2 → 1.4.3:** nada muda no arquivo.
- **2.0 → 1.4.3:** a `version` lida (6) é **mantida**, na carga e na gravação;
  a migração só anda para a frente. Assim a 2.0 não "remigra" um arquivo que a
  1.4.3 regravou, e a 1.4.3 não apaga o número que a 2.0 precisa ver. Um valor
  que a 1.4.3 não conhece cai para o padrão dela (e a cópia fica no `.bad`);
  as chaves que ela não tem são descartadas na próxima gravação, porque o
  `Config` não usa `deny_unknown_fields`.
- **1.4.3 → 2.0 de novo:** a 2.0 vê `version = 6` e não migra. O que a 1.4.3
  descartou ao gravar volta ao padrão da 2.0 (o PR-40 decide se lê o `.bad`).

**Gravação (`save` → `save_to`):** `files::write_atomic` grava
`config.toml.<pid>.<n>.tmp` na mesma pasta, faz `sync_all` e troca com `rename`.
No Windows o `rename` do std usa `MoveFileExW(REPLACE_EXISTING)`; um erro
(como `SHARING_VIOLATION`) vai para o log, e o arquivo anterior continua. O
mesmo vale para `update.toml` e o cache de letras. Um `.tmp` de outra execução
é ignorado pela carga.

**Testes:** variante desconhecida (as outras chaves ficam, sem gravar),
tabela com uma chave ruim, erro de sintaxe com `.bad`, `.bad` existente não
sobrescrito, NaN e infinito, `version = 6` mantida, migração já sanitizada,
`.tmp` velho ignorado, primeira execução e nome antigo do app.

**Correções da revisão (mesmo branch):**
- Numa carga tolerante (inclusive com erro de sintaxe), `login_default_applied`
  vem `true`. Antes, os padrões traziam `false`, e o `apply_login_default` da
  inicialização gravava os padrões por cima na mesma abertura (e, no Mac,
  religava o item de login de quem o tinha desligado).
- Com erro de sintaxe, a `version = N` do topo do texto é lida assim mesmo, e
  a maior vale: um arquivo da 2.0 com erro continua 6.
- O `.tmp` leva o PID **e um contador por gravação**: duas threads gravando
  juntas não dividem mais o mesmo `.tmp`.
- Um `config.toml` que é link simbólico (dotfiles) continua link: a gravação
  vai para o arquivo de destino.

**Pendente:**
- O `save()` chamado de fora (`Shared::update_config`) não roda o `sanitize()`;
  os valores vêm da interface, que já limita. O M2 pode unificar.
- Os `.tmp` órfãos de uma execução morta no meio da gravação não são
  apagados (são poucos bytes e ignorados).

## 2.0 (branch `m3a`, etapa 3a, M3)

**Três defeitos que já existiam**, cada um com um teste que falhava antes:
- `fix(config): gravar sempre passa pelo sanitize`: o `Shared::update_config` e o
  `save_config` gravavam o que viesse de quem chama (um NaN, um valor fora da
  faixa). A memória e o arquivo agora ficam iguais e na faixa.
- `fix(config): restaurar padrões não rebaixa a version`: `Config::reset_keeping`
  guarda a `version`, o `login_default_applied` e o `onboarding_done`. No Mac o
  idioma também continua. Os dois botões passam por `Config::restore_defaults`
  (`17da099`), para o teste pegar o caminho deles; o `reset_keeping` é privado.
- `fix(config): arquivo ilegível não vira instalação nova`: só `NotFound` do
  arquivo **e** do nome antigo do app conta como instalação nova. Outro erro
  (travado, sem permissão): os padrões valem na memória, com `unread` (fora do
  arquivo), e **nada é gravado** até uma carga que dê certo. Antes, o "abrir ao
  iniciar a sessão" religava e a próxima mudança gravava os padrões por cima.

Nos testes, `Config::path()` só devolve o caminho que o teste pôs: nenhum teste
grava na config da pessoa.

**PR-40 `feat(config): config v6`**

`version = 6`. Campos novos, todos com default; nenhum aparece nas telas ainda:

| Campo | Valores (padrão em negrito) | Quem vai usar |
|---|---|---|
| `idle_widget` | `full`, **`compact`** (só instalação nova), `hidden` | PR-52 |
| `idle_after_min` | **5**, de 0 a 240; 0 = só sem sessão (D-1) | PR-52 |
| `art_click` | **`open_player`**, `open_card`, `nothing` | PR-50, 51 |
| `motion` | **`full`**, `reduced`, `off` | PR-60 |
| `cover_viz` | **`bars`**, `vinyl`, `none` | PR-64 |
| `[sources]` `mode`, `ids` | **`all`**, `only`, `except`; lista vazia | PR-53 |
| `onboarding_done` | **`false`** na instalação nova | PR-85 |

- **`always_show_widget` continua no arquivo, como espelho** de
  `idle_widget != hidden`. Um `serde(alias)` não serviria: um bool não vira
  `IdleWidget`, e toda config v5 cairia na carga tolerante. Quem lê no código é
  `idle_visible()`; quem muda é `set_idle`/`set_idle_visible`; o `sanitize` refaz o
  espelho.
- **A migração é pela ausência da chave** (`keep_choices`), e não pela `version`:
  a 1.4.x regrava a v6 sem as chaves que não conhece e mantém o número 6. Sem
  `idle_widget`, `true` vira `full` e `false` vira `hidden`; sem `onboarding_done`,
  `true`. Com as duas chaves do widget, vale a nova. Uma chave que caiu na carga
  tolerante conta como ausente.
- **Instalação nova** (nenhum arquivo): `compact` e `onboarding_done = false`. Quem
  tem arquivo, mesmo vazio ou com erro de sintaxe, recebe `full` e `true`.
- **`compact` age como `full`** até o PR-52. O interruptor "Sempre visível" das telas
  continua: desligar vira `hidden`; ligar vira `full`, sem mexer em quem já está no
  `compact`.
- **Limites de `sources.ids`:** 200 ids de até 256 bytes; apara, tira controles, vazios
  e repetidos, e descarta o longo (nunca fatia). Um item que não é texto cai sozinho.

**Compatibilidade:**
- 2.0 → 1.4.2 e 1.4.3: as chaves novas são ignoradas (nenhuma das duas usa
  `deny_unknown_fields`), as que elas conhecem continuam e o widget escondido
  continua escondido, pelo espelho. O `compact` volta como `full`.
- **O que fica:** os valores novos de enums antigos (a partir do M5) fariam a 1.4.2
  voltar tudo aos padrões; a 1.4.3 perde só a chave. Só lançar a 1.4.3 antes reduz.

**`sources.toml` (só o formato; o código nasce no PR-53, com quem usa):** os apps
vistos ficam fora do `config.toml`, para uma gravação automática nunca tocar nas
preferências. Na pasta da config:

```toml
# Apps de música que o Taskbeat já viu. Pode apagar.
version = 1

[[source]]
id = "Spotify.exe"          # o mesmo id de `sources.ids`
name = "Spotify"
last_day = "2026-11-30"     # o dia em que tocou, e só o dia: sem hora nem música
```

- Até 50 entradas, descartando a de `last_day` mais antigo; id e nome com os limites
  de `sources.ids`.
- Carga tolerante (uma entrada ruim cai sozinha; um arquivo ruim é ignorado) e
  gravação por `files::write_atomic`, no máximo uma vez por dia por app.
- O botão "Limpar" (M4) apaga o arquivo. Ele nunca sai da máquina.

**Testes:** `tests/config/*.toml`. O repositório público começa na v5, então as
fixtures v0 a v4 são **reconstruídas** a partir da migração; as v5 e a v6 regravada
pela 1.4.3 seguem o formato delas. `padroes_do_mac_sao_os_de_antes` compara os mesmos
padrões de sempre, sem a `version` (que não é preferência).
