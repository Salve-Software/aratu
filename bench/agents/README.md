# Apps written by coding agents

How well does a coding agent write an app in Aratu, when it knows nothing of it? The results are in
`docs/benchmarks/`, and the reasons in ADR-0118.

```sh
python3 bench/agents/start.py /tmp/agents one bookshelf
```

makes a new project with what a user of Aratu has, builds it once, and prints the request. Give that
to a new agent, and nothing else: it must not see this repository. When it is done:

```sh
python3 bench/agents/report.py /tmp/agents/one <transcript.jsonl>
```

A second run, `two`, begins in some seconds. Another version of Aratu needs a folder of its own.

There are two requests: `bookshelf`, with a list, a form and what is kept on the disk, and `harbors`,
with a server, gestures, and a chart that is drawn by hand.

It tells how long the agent took, how much it read, how often it compiled and what the compiler said.
The transcript has a line of JSON for each message, with the names of the tools that the agent used:
`steps_of` in `report.py` reads those of one agent, and others need another one. Read what it says that
made it lose time, look at its pictures, and use its app: the numbers do not tell whether it is good.

Measure after each change of the interface, of the documentation or of `aratu new`, with the same
request and the same model, and one agent more for what it was not made for. One run varies by
minutes.
