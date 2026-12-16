# app consent: vision

Consent is the one place in `app` that puts a request to the participant
and gives back their answer.

## Why

Every approval happens in a view that no mod can cover or imitate (app
vision). One capability holds that view, the queue of requests and the
words of each grant, so every request reads the same and no path answers
around it.

## Role

Controller and interfacer.

## Goals served

| Goal | How consent serves it |
|---|---|
| V5 Safe by default | Nothing is installed, granted or signed without the participant's yes in a view that stays above every mod. |
| V6 Chosen trust | Each request names who asks, the publisher, and what each grant lets a mod do, in plain words. |
| V1 Own environment | The participant withholds any grant, and a managing mod changes nothing without the participant. |

## Responsibilities

- decides the order of requests and the answer when the participant gives none;
- does the consent view: its look, its mark, its delay before approve;
- does the words of each grant, plan, signature and managing mod's request;
- knows which requests are open and which answers each one takes.

## Secrets

How requests queue and wait; how the view resists imitation; how the mark
is made.

## Never

- **app:VB6** Never decides whether a plan, a grant or a signature is valid: `host`, `pkg` and `dist` do.
- **app:VB7** Never shows a mod's own content: the windows capability does.
- **app:VB8** Never takes an answer from outside the app's process: the local API of `host` carries no answer.

## Collaborators

Relies on the participant's answer alone. Relied on by the runner of mods
and the publisher of the home, which ask, and by every other capability of
`app` that needs a yes.

## Success

- A closed view, a quit or ten minutes without an answer deny the request.
- A hostile page cannot cover, imitate or answer the consent view.
