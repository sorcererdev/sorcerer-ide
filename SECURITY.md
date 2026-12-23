# Security policy

## Reporting a vulnerability

Please report a vulnerability privately, not in a public issue. Use GitHub's private
vulnerability reporting: on the repository's Security tab choose **Report a vulnerability**. If
that button is missing, open a public issue that asks for a private contact and gives no details
of the problem.

Say which version or commit you used, what you did and what happened. Do not include other
people's code or secrets.

## What is in scope

The project is early and nothing is released yet, but reports are welcome now. In scope is the
code in this repository. As the core grows, the parts that matter most are:

- what an agent can do: an agent acts only through the tool server's fixed set of tools, and a
  way for a session to act outside them, or to call a tool it was not allowed, is a
  vulnerability;
- what leaves the machine: the core, or anything it starts, sending code, keys or files
  somewhere the user did not choose;
- reading or writing files outside the project the user opened.

Problems in the tools the IDE works with (an agent's own program, a model provider, the Sorcerer
tools) are for those projects.
