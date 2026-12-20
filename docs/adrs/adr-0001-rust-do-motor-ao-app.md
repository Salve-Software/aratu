# ADR-0001: Rust do Motor ao App, sem Camada de Script

**Status:** Aprovado
**Data:** 2026-12-19
**Versão:** 1.0

---

## Contexto

**Situação Atual:**
O Aratu nasce com uma meta só: ganhar do nativo (UIKit, SwiftUI, Views, Compose) em benchmark
público. Os frameworks multiplataforma de hoje pagam um custo fixo pela linguagem do app: o
React Native interpreta bytecode no Hermes, e o Flutter roda Dart com coletor de lixo.

**Problema Identificado:**
Escolher em que linguagem o motor é escrito e, mais importante, em que linguagem **quem usa o
framework** escreve o app.

**Requisitos:**

- Nenhum interpretador, JIT ou coletor de lixo no processo
- Várias threads compartilhando a cena sem data race
- Rodar em iOS e Android a partir da mesma base

---

## Decisão

Rust para o motor **e** para o código do app. App e framework compilam juntos, num binário só
de código de máquina ARM64.

---

## Alternativas Consideradas

- **TypeScript no app, motor em Rust ou C++** (o modelo do React Native e do One). Rejeitada:
  a lógica do app volta a ser interpretada ou a depender de um runtime, e a fronteira entre as
  duas linguagens vira custo por chamada. Foi descartada pelo critério de desempenho, não por
  impedimento técnico.
- **C++.** Mesma velocidade e bibliotecas gráficas mais maduras (Skia, HarfBuzz), mas o
  compilador não barra data race nem uso de memória liberada, e a arquitetura depende de
  várias threads mexendo na mesma cena.
- **Zig.** Mesma velocidade e compilação rápida, mas ainda antes da 1.0 e com poucas
  bibliotecas de GPU e texto.
- **Swift e Kotlin nativos.** São o adversário do benchmark, e exigem duas bases de código.

---

## Consequências

**Positivas:**

- O compilador otimiza app e framework como uma coisa só, com inlining entre os dois
- Paralelismo sem medo: código com data race não compila
- Sem pausa de GC e sem custo de ponte

**Negativas:**

- Rust é difícil de aprender, e código de UI briga com o borrow checker. Mitigação: elementos
  e signals são IDs em colunas, não referências.
- Compilação lenta. Hot reload não vem de graça e entra no roteiro (fase 10).
- Código compilado não pode ser atualizado por OTA: Apple e Google proíbem baixar código
  executável. O OTA do Aratu atualiza dados, não lógica (fase 9).
- Menos gente sabe Rust do que TypeScript, o que limita a adoção.

---

## Referências

- `docs/ROADMAP.md`
- `docs/contributing/performance.md`
