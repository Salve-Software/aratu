# Rust para quem vem de TypeScript

Como a comunidade escreve projetos grandes em Rust hoje, e como isso aparece no Aratu. As
regras curtas estão em `docs/contributing/rust.md`; aqui está o porquê.

## O equivalente de cada coisa

| No mundo TypeScript            | Em Rust                                   | No Aratu                          |
| ------------------------------ | ----------------------------------------- | --------------------------------- |
| npm, yarn                      | `cargo`                                   | `cargo build`, `cargo test`       |
| `package.json`                 | `Cargo.toml`                              | um na raiz e um por crate         |
| `yarn.lock`                    | `Cargo.lock`                              | commitado                         |
| pacote npm                     | crate                                     | `aratu-scene`, `aratu-render`     |
| monorepo com workspaces        | workspace do Cargo                        | `crates/*` e `examples/*`         |
| `node_modules/`                | `target/` (compilados) e `~/.cargo`       | `target/` fica fora do git        |
| Prettier                       | `rustfmt` (`cargo fmt`)                   | sem configuração, padrão puro     |
| ESLint                         | `clippy` (`cargo clippy`)                 | zero warning                      |
| `tsc --noEmit`                 | `cargo check`                             |                                   |
| Jest                           | `cargo test`, embutido na linguagem       | teste no mesmo arquivo do código  |
| `index.ts` que reexporta       | `lib.rs` com `pub use`                    | a fachada de cada crate           |
| `interface`                    | `trait`                                   | `App` em `aratu-shell`            |
| `type A = B \| C`              | `enum` com dados                          | `Input`, `Acquired`               |
| `T \| undefined`               | `Option<T>`                               | `layer.rect(id)`                  |
| `throw` e `try/catch`          | `Result<T, E>` e o operador `?`           | `Result<Self, Error>`             |
| `export`                       | `pub`                                     | privado é o padrão                |
| scripts do `package.json`      | `cargo xtask` ou `just`                   | ainda não temos                   |

## Como um projeto grande se organiza

**Um workspace com muitos crates pequenos.** rust-analyzer, Bevy, Zed e o próprio wgpu têm a
mesma cara: uma pasta `crates/` plana, cada crate com uma responsabilidade e um prefixo comum.
O motivo é prático. O crate é a unidade de compilação: mexer em um não recompila os que não
dependem dele, e a fronteira entre crates obriga a dependência a andar numa direção só.

**`lib.rs` é só a fachada.** Os módulos são privados (`mod layer;`) e o que é público sai por
`pub use layer::Layer;`. Quem usa escreve `aratu_scene::Layer` e nunca sabe em que arquivo
aquilo mora, então dá para reorganizar por dentro sem quebrar ninguém.

**Tudo é privado até você dizer o contrário.** É o inverso do hábito de exportar tudo. Em
Rust, cada `pub` é uma promessa de manter aquilo funcionando.

**Versões das dependências moram na raiz.** `[workspace.dependencies]` no `Cargo.toml` da
raiz, e cada crate só diz `wgpu.workspace = true`. Um lugar para atualizar.

## O que muda na cabeça

**Dono único.** Cada valor tem um dono, e o compilador sabe quando ele morre. Não tem GC nem
`free`. Você empresta com `&` (leitura, vários ao mesmo tempo) ou `&mut` (escrita, um só).
É essa regra que impede duas threads de escreverem no mesmo dado.

**Erro é valor.** Função que pode falhar devolve `Result`. O `?` no fim de uma chamada quer
dizer "se deu erro, devolve o erro para quem me chamou". Não existe exceção voando.

**Sem `null`.** Ausência é `Option<T>`, e o compilador obriga a tratar o caso vazio.

**Dado e comportamento são separados.** `struct` guarda dados, `impl` dá métodos, `trait`
descreve o que vários tipos sabem fazer. Não existe herança de classe.

**O compilador é chato de propósito.** Se compilou, uma classe inteira de bug não existe:
memória liberada duas vezes, data race, caso de `enum` esquecido no `match`.

## Erros, do jeito da comunidade

Biblioteca define o próprio erro, com o crate `thiserror`, e propaga com `?`:

```rust
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no usable graphics adapter: {0}")]
    Adapter(#[from] wgpu::RequestAdapterError),
}
```

`unwrap()` derruba o programa se der erro. Em teste é normal; em código de biblioteca é
proibido. `expect("motivo")` é a versão que explica, usada só para o que não pode acontecer.

## Testes

O teste de unidade fica **no mesmo arquivo** do código, num módulo `tests` que só compila em
`cargo test`. Teste de integração, que usa o crate por fora, fica na pasta `tests/` do crate.
Não precisa instalar nem configurar nada.

## Ferramentas do dia a dia

```sh
cargo check                      # confere tipos, sem gerar binário (o mais rápido)
cargo test --workspace           # todos os testes
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt                        # formata tudo
cargo run -p rects --release     # roda o exemplo
cargo add nome -p aratu-render   # adiciona dependência a um crate
cargo tree -p aratu-render       # quem depende de quem
```

## O que os projetos grandes também têm, e nós ainda não

- **CI** rodando `fmt --check`, `clippy -D warnings` e os testes a cada push.
- **`cargo deny`** conferindo licença e falha de segurança das dependências.
- **`rust-toolchain.toml`** fixando a versão do compilador para todo mundo.
- **`criterion`** para micro-benchmark com estatística.
- **`cargo nextest`**, um executor de testes mais rápido.
- **`xtask`**, um crate do próprio workspace que faz o papel dos scripts do `package.json`.
- **Miri**, que executa testes procurando comportamento indefinido em código `unsafe`.

## Para ler código bom

- rust-analyzer: organização de workspace e estilo de módulo.
- Bevy: dados em colunas (ECS) em escala.
- Zed e o GPUI: UI na GPU em Rust.
- API Guidelines (rust-lang.github.io/api-guidelines): nomes e forma de API pública.
