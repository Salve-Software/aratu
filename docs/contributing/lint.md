# Lint e formatação

```sh
cargo fmt
cargo clippy --workspace --all-targets -- -D warnings
```

**Meta: zero erro e zero warning.** Warning acumulado vira ruído e o próximo erro real passa
despercebido.

## rustfmt decide o estilo

Não existe `rustfmt.toml`. O padrão do rustfmt é o estilo da comunidade inteira, e discutir
largura de linha não deixa nenhum frame mais rápido. Não formate à mão: escreva e rode
`cargo fmt`.

## Lints do projeto

Ficam em `[workspace.lints]` no `Cargo.toml` da raiz, e cada crate herda com
`[lints] workspace = true`.

**`unsafe_code = "forbid"`.** Nenhum crate tem `unsafe` hoje. Quando um precisar (shell nativo,
GPU sem validação), ele troca para `deny` no próprio `Cargo.toml`, isola o `unsafe` num módulo
pequeno e registra o motivo numa ADR.

## Suprimir um lint

Só com `#[expect(nome_do_lint, reason = "...")]`, no menor escopo possível. `#[allow]` solto
não entra: ele continua lá depois que o motivo some, e o `expect` avisa quando deixa de ser
necessário.

## Ao mexer no lint

- Lint novo precisa de motivo. Se for gosto, é assunto do rustfmt.
- Formatação em massa vai em commit próprio (`style:`), nunca junto com mudança de lógica.
- Corrija o que o clippy aponta em vez de calar. Ele quase sempre aponta o jeito idiomático.
