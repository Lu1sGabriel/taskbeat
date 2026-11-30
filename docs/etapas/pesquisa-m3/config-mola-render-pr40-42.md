Caminhos relativos a a cópia do `m2c`. **[L]** = li no código. **[D]** = dedução ou cálculo meu. Nada foi compilado nem rodado. A `main` da 1.4.2 li por `git show v1.4.2`.

## Veredito
- **PR-40:** sustenta-se, com quatro correções: migrar por ausência da chave, espelhar `always_show_widget`, separar `seen_sources`, e adiar `pinned`.
- **PR-41:** o `Spring` sim. "Toggle usa Spring por dentro" **não** se sustenta.
- **PR-42:** só `fill_rect` + `BgCache` faz sentido agora. `Mip` já existe, e `draw_image_rotated` não é extração e fica sem uso até o PR-64.

---

## 1) PR-40: config v6

**Como é hoje [L]**
- `#[serde(default)]` no container, sem `deny_unknown_fields` (config.rs:448-450). `version` ausente vira 0 (651-654).
- Falhou o `from_str`: `.bad` e chaves uma a uma (893-921, 1080-1112). `version` vira o maior valor (917-919); só migra para a frente (929).
- Grava só se migrou ou se o arquivo não existe, e nunca após carga tolerante (953). `sanitize` antes (952).
- `update_config` grava **sem** `sanitize` (shared.rs:390-396), pendência já anotada (docs/historico/config.md:64) e contrária ao CLAUDE.md.

**v6 na 1.4.3**
- [L/D] Campos novos são ignorados e a versão 6 fica. `always_show_widget` ausente vira `true` (config.rs:698): **quem escolheu `Hidden` volta a ver o widget**.
- [D] Na primeira mudança, a 1.4.3 regrava sem `idle_widget`, `onboarding_done`, `sources` e `pinned`, mas com `version = 6`.
- [L] De volta à 2.0, não há migração; docs/historico/config.md:43-44 deixa isso para este PR. [D] `version < 6` daria `Compact` e tutorial a um usuário antigo, e apagaria as fixadas.

**v6 na 1.4.2**
- [L] Sem enum novo em campo antigo, abre bem.
- [L/D] Os perigosos são os do M5 (`WidgetTint::Animated`, `CardStyle::Animated`, `NotchBg::Animated`). O arquivo todo vira padrões (`load` da 1.4.2, 865-871), com `login_default_applied=false`, e `main.rs:188` dela grava por cima **na mesma abertura**. Nenhum PR conserta a 1.4.2; só a 1.4.3 lançada antes ajuda.

**Alias ou leitura única?**
- [D] `serde(alias)` é pior: bool não vira `IdleWidget` sem `deserialize_with`; sem isso, **toda v5 cairia na tolerante e geraria `.bad`**. Com as duas chaves presentes, dá "duplicate field".
- [L] `skip_serializing` quebra `padroes_do_mac_sao_os_de_antes`, que exige a chave serializada (config.rs:1180-1262).
- **Recomendo:** manter `always_show_widget: bool` gravado como espelho (`idle != Hidden`, sincronizado num `set_idle()` e no `sanitize`), e `idle_widget` lido por **ausência** (`Option` ou checagem na `Table`). Ausente: `true` vira `Full`, `false` vira `Hidden`. Isso cobre v0-v5, ida e volta pela 1.4.x e carga tolerante. Com as duas, `idle_widget` vence.

**Instalação nova ou atualização**
- [L] `load_from` trata **qualquer** `Err` de leitura como "nada salvo" (889-890), até arquivo travado ou sem permissão. Usar só `ErrorKind::NotFound` do arquivo e do legado.
- `onboarding_done`: ausente em arquivo existente = `true`; `false` só no ramo "novo". O ramo de erro de sintaxe parte de `Config::default()` com versão ≥ 6 (907-919) e **não migra**: pôr ali `onboarding_done=true` e `Full`, como já se faz com `login_default_applied` (914).
- [L] O arquivo nasce na 1ª carga (953-955). [D] Logo `first_run && !onboarding_done` (plano:809) perde o tutorial se o app cair ou for fechado antes. Usar só `!onboarding_done`.
- [L] **"Restaurar padrões"** faz `..Config::default()` (settings/input.rs:208; mac/settings.rs:931). [D] Zeraria `onboarding_done`, fixadas e filtro, trocaria para `Compact`, e **rebaixa `version`** de arquivo mais novo. Criar `Config::reset_keeping(&self)`.

**dead_code**
- [L] `notch_*` e `NotchWing` existem sem `cfg` no Windows (config.rs:622-633, 405-413) e o CI nega avisos (windows.yml:45, linux.yml:51, macos.yml:45).
- [D] Campos e variantes com derive de serde não acusam. Métodos e tipos sem serde, sim (precedente: `cfg(windows)` em 308-315).

**Tolerância dos campos novos [D]**
- `SourceFilter` precisa de `#[serde(default)]` próprio: sem ele, a montagem subchave a subchave (1091-1103) falha em todas. `mode = Only` desconhecido vira `All`: falha aberta, aceitável, mas registrar.
- `Vec<SeenSource>`/`Vec<Pinned>` caem **inteiros** por um item ruim (a tolerância só desce em `Table`, 1087). Usar desserialização por elemento, e `player` como `String`.
- `PlayerKind` só nasce no PR-71 (plano:134-136), e `Mpris(String)` vira tabela dentro de `[[pinned]]`.
- Tabelas no fim, depois de `version`: `version_in` para no primeiro `[` (1056).
- **Falta no plano `idle_after_min`** (D-1, plano:30) e a opção de bateria (plano:667).

**sanitize [D]**
- `sources.ids` ≤ 200 × 256 bytes; seen ≤ 50 (plano:617); pinned ≤ 100, nome ≤ 200, URI ≤ 2048. Aparar, deduplicar, tirar controles, descartar (não fatiar) o longo. `last_seen` futuro = agora.
- Aplicar também em `update_config`.

**Privacidade de `seen_sources`**
- [D] É histórico de uso com horário, num arquivo que se anexa em relatos e se copia em até 6 `.bad`. Cada escrita clona a config, sobe `config_version` e, no Linux, dispara o inotify (linux/mod.rs:100-123), com corrida contra edição manual.
- **Recomendo** `sources.toml` à parte (`write_atomic`), granularidade de dia, grava só em app novo ou dia novo, com "Limpar".

**Compact antes do PR-52**
- [D] O M3 termina em beta.1 (plano:570), com instalação nova em `Compact` sem desenho. Definir `idle_visible() = != Hidden`; `Compact` age como `Full` até lá.
- **Leitores [L]:** overlay/frame_loop.rs:418, settings/preview.rs:366, mac/notch.rs:543, linux/island.rs:356; teste em island.rs:1035.
- **Telas [L]:** Windows: settings/mod.rs:80, model.rs:168-171, 874, 983, 1120, 1212, preview.rs:111, 134. Mac: mac/settings.rs:33, 169, 361, 409, 460. Linux não tem tela.
- Manter o interruptor até o PR-52: desligar = `Hidden`; ligar = `Full`, sem mexer se já for `Compact`. Expor três opções agora mostraria uma morta.

**Testes que mudam [L]:** `version_maior...` usa 6 como "futuro" (1401-1416; vira 7); `migracao_grava...` espera 5 (1424). Fixtures por `include_str!`: o `tests/` ainda não existe e não há `[lib]` [D].

---

## 2) PR-41: mola

**Usos reais do Toggle [L]:** só o card do Windows (overlay/flyout.rs:171-172, 178, 271, 277, 369) e o GIF de teste (demo_gif.rs:949-973). "A seguir" usa `timed_pose` (overlay/acrylic.rs:473) e a prévia usa `pose` direto (settings/model.rs:1167-1185). Trocar só o Toggle **diverge da prévia**, contra o cabeçalho de anim.rs:1-5. No Mac e no Linux o módulo é `allow(dead_code)` (main.rs:26-28).

**O que quebra [D, com contas]**
- **Dupla suavização:** `v` é *tempo normalizado*; bezier, `spring()`, glow e ring são funções dele (anim.rs:127-197). Mola + `ease_enter` muda os 8 estilos; o glow do Pop, amarrado a `t = 0,26`, distorce.
- **Fim:** `v >= 1.0` escolhe a curva de fechar (231), `v <= 0` esconde a janela (flyout.rs:172) e `moving()` decide quadros cheios e o `flyout_tmp` (277, 369). Com ω = 4,744/duração, 0,1% chega em **1,95× a duração**: o dobro de quadros caros, card quase invisível vivo, e fechar logo após abrir usa a curva de **abertura**.
- **Testes:** `inverter_no_meio_nao_pula` (470-488) dá 40 quadros. O Pop a 0,46 s chega a v ≈ 0,992, não troca de fase e não zera: **falha** em `assert_eq!(t.v, 0.0)`. `padrao_igual_ao_de_antes` passa, pois chama `pose` direto: não protege o caso real.
- **API:** `Toggle.v` é posição; `Spring.v` é velocidade. `pub v` e o literal `Toggle { v, phase }` (494) prendem o formato.
- [L] O `dt` do Windows já vem em 1..100 ms (frame_loop.rs:297); "dt 5 s" protege outros chamadores.

**Alternativas**

| | Prós | Contras |
|---|---|---|
| A. Plano (Spring dentro) | uma mudança | tudo acima, e duração configurada deixa de valer |
| B. `Spring` novo, Toggle intacto | risco zero; serve a 43, 52, 64 | não tira o solavanco; no Windows é dead_code até um consumidor |
| **C. B + taxa suave só na inversão** (`v += taxa·dt`; a taxa vai a ±1/dur em ~40 ms) | trajetória sem interrupção idêntica; mesmos fins; some o tranco | dois mecanismos |
| D. Spring por canal da pose (dy, scale, alpha) | o "certo" a longo prazo | refaz 8 estilos, prévia, GIF; visual |

Recomendo **C agora, D no PR-60** com aprovação visual. Consumidor do `Spring` sem dead_code: juntar ao PR-43, ou usá-lo como filtro da taxa em C. `mixer_anim` (flyout.rs:197) tem o mesmo problema: `ease_move` por cima (flyout.rs:27).

**Forma fechada** (y0 = x−T, c = v0 + ω·y0, e = exp(−ω·dt)):
- x' = T + (y0 + c·dt)·e
- v' = (v0 − ω·c·dt)·e

**Repouso:** |y| < ε **e** |v| < ε·ω; aí x = T, v = 0, devolve `false`. ε depende da unidade (≈5e-4 em 0..1; 0,25 em px): a interface do plano **não tem ε**; pôr `with_eps` ou exigir unidades normalizadas.

**"Response ≈ 95%" determina ω?** Sim, do repouso: (1+a)e^(−a) = 0,05, a = 4,744, **ω = 4,744/response**. Não é o `response` do SwiftUI (2π/ω). 99% em 1,40×; 99,9% em 1,95×.

**"Sem overshoot"** só vale do repouso: passa do alvo se |v0| > ω|y0| na direção dele (retarget para alvo mais perto). O teste deve dizer "do repouso" e "reversão não sai de 0..1"; larguras usam clamp.

**Números:** `dt` não finito ou ≤ 0 = não anda. ω = 0 nunca chega e NaN contamina: `response` não finito ou ≤ 0 = salto (caso `CardAnim::None`). ω·dt > 40 = salto (evita inf·0). `exp` negativo só vai a 0, não estoura. x, v ou T não finitos = x = T finito, senão 0.

---

## 3) PR-42: render

**lyrics_bg [L]**
- `fill` (291-371) escreve `row_mut` na tela inteira, opaco, **sem respeitar clip**. Cache `thread_local` único (65-71) com src, prev, field, rows, dither, xs e rascunhos. Chamador: lyrics_view.rs:1320, por Windows, Mac, prévia e testes; `forget` em lyrics_view.rs:517-522. Custo 6,3-6,4 ms em 2560×1440, grade 2,8-4,0 (docs/medicoes/2.0-m2a.md:140-141).
- [D] Memória ≈ 2,3 MB em 1440p (`rows` ≈ 1,2 MB); num widget, os 110-220 KB do `src`/`prev`. Uma prévia hoje pode invalidar o cache da letra só na mesma thread (Mac).

**fill_rect [D]**
- A assinatura perdeu `Option`: hoje `art` e `t` são `Option` e "sem capa" usa degradê (85-91). Manter `Option<&Image>`.
- Pixel a pixel: para r = tela e raio 0, manter o **caminho atual** (grade por `div_ceil(12)`, `xs` e Bayer relativos à origem). Retângulo com clip, canto ou alfa é ramo à parte, com máscara SDF. Origem arredondada a inteiro.
- **Fora da tela inteira não há referência antiga**; o teste é continuidade e clip.
- `BgCache`: dono = cada janela; para `view::draw(&View)` imutável, novo `&mut BgCache` (afeta todos os construtores de `View`). Mais barato: `thread_local` da letra em lyrics_view passando `&mut`. BG e FS_LEFT já são assim (511-514).
- Linux: módulo e `row_mut` são Windows/Mac (main.rs:82, render.rs:736). Abrir só no PR-63, senão dead_code.

**Mip já existe [L]:** `Image::mip(level)`, caixa 2×2, `OnceLock` por imagem (render.rs:19, 206-236); usado em `draw_image_src` (1203-1217) e no desfoque (ui/layers.rs:28-31). `resampled` (média de área, 4 tamanhos em cache) é documentado como **melhor** que mip + bilinear (143-146).
- [D] Um `Mip` novo duplica. No máximo `Image::mip_for(dst_px)`. Memória: capa 384² = 590 KB, mips +197 KB.
- [D] "Abrir o card escala pelo `Mip`" (plano:639) não faz sentido: Pop/Zoom vão de 0,8 a 1,04 (redução ≤ 1,25×), abaixo do primeiro nível. O custo real é `resampled` recalculado por quadro, numa `Image::plain` nova (acrylic.rs:541; render.rs:1203-1210).

**draw_image_rotated [D]**
- `layer` (125-162) mistura `[f32;3]` opaco com borda larga (0,7-1,25) e UV presa. A nova lê `u32` BGRA premultiplicado (render.rs:1-2, 8), cobertura circular AA e `blend_premul`. **Só o UV girado é comum**: escrever nova, `layer` intacta. O molde é `blit_mask_xform` (render.rs:1043-1077).
- Antes de girar: `resampled(2r, 2r)`, não mip. Ângulo em `f64` reduzido. Como método, `pub fn` sem uso dá dead_code: **esperar o PR-64**.

---

## Decisões do dono
1. **Toggle:** C agora; visual (D) só no PR-60. *Recomendo.*
2. **Espelho de `always_show_widget` gravado** e migração por ausência da chave. *Recomendo.*
3. **`seen_sources` fora do config.toml**, por dia, com "Limpar". *Recomendo.*
4. **Enxugar o M3:** sem `Mip` e `draw_image_rotated` (este vai ao 64); `pinned` vai ao 72 (só default, sem migração; contraria "migração única", proximas-versoes:27). No PR-40: `idle_widget`, `idle_after_min`, `onboarding_done`, `art_click`, `motion`, `cover_viz`, `sources`. *Recomendo.*
5. **Padrão `Compact` para quem instala a beta.1** (age como `Full` até o PR-52) e **tutorial para esses** no rc (`!onboarding_done`). *Recomendo sim aos dois.*

## Riscos
- Ida e volta 2.0→1.4.3→2.0 perde `sources` e fixadas de qualquer modo: guardar em arquivo próprio ou ler o `.bad` (só existe se houve carga tolerante).
- 1.4.2 apaga tudo após os enums do M5.
- "Restaurar padrões" apagando dados do usuário.
- Alongar a animação do card (dobro de quadros), se A.

## Testes
- **40:** fixtures v0-v5 (`true`, `false`, ausente); v6 ida e volta; v6 regravada por lógica 1.4.3 (sem chaves novas) mantém a escolha; `Hidden` grava `always_show=false`; nova × `NotFound` × ilegível × sintaxe; item ruim em lista não derruba os outros; limites; reset preserva onboarding, dados e versão; `version = 7` mantida.
- **41:** step(a)+step(b) = step(a+b); 95% em `response` (±1%); monotônica do repouso; v contínua no retarget; reversão em 0..1; dt ∈ {0, −1, 5, 1e9, NaN, inf}; response 0/NaN; repouso exato; Toggle sem interrupção **bit a bit** igual a 60, 120 e 144 Hz; pose e derivada contínuas na inversão.
- **42:** hash dourado do `fill` **gravado antes** do refactor (3 tamanhos, t, mix 0/0,5/1, com e sem capa, troca de música); rect com clip não escreve fora; dois caches intercalados = isolados; alocação zero no 2º quadro; `fundo_custo` antes e depois.

## Tamanho (linhas, com testes) [D]
- PR-40: 500-700 (M).
- PR-41 em C: 250-350 (P/M); em A, +300 e revisão visual.
- PR-42 reduzido: 300-400 (M); completo, 600-800.
