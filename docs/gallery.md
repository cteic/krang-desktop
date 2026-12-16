# Gallery

Fifteen recordings of the app, each made again by one command:
`scripts/record-demos.sh`.

The projects, issues, calendars and figures are made up. The agents, the
tracker, GitHub and the phone are stand-ins in `scripts`. The window, the
clicks and the keys are real: each press lands on the button that is there.
The pointer, the ring around a click and the name of a key are drawn for the
recording. Some waits for a list to load are cut.

## A day in a quarter of a minute

The list for the day, a question to an agent, and a change to read.

![The dashboard, then a chat that streams its reply beside the project's files, then the coloured diff of a pull request](images/demos/hero.gif)

## Projects

A tab for each project and a panel with its chats. The panel is sized by its edge, and an earlier chat reopens with a click.

![Moving between two projects by their tabs, dragging the panel wider, and reopening an earlier chat](images/demos/projects.gif)

## Dashboard

Filter the list, tick an issue off, take it back, then finish three old ones together.

![Filtering the issues, marking one done, pressing Undo, then selecting three old issues and marking them done](images/demos/dashboard.gif)

## Reading a pull request

Only what is new since the last visit, a move between changes, a note on a line, a viewed mark, and the page that shows what would be posted. The recording stops there.

![Reading a pull request: only the new lines, a note on a line, and the page that shows the whole comment](images/demos/review.gif)

## A question before a command

The agent asks in its own chat. Nothing runs until you answer, and no answer in 25 minutes is a no.

![An agent asks to run the import tests, Allow once is pressed, and the chat says that the tests pass](images/demos/permission.gif)

## A terminal asks too

`kd term` asks for a new terminal. The window shows the command and the folder, and it opens after Allow once.

![A terminal asks to run a command, Allow once is pressed, and a second terminal opens and runs the tests](images/demos/command.gif)

## A terminal calls you

A program in one terminal asks for you while you type in the other. Its edge and its marks show, the Dashboard row counts it, Cmd+J goes back there, and the first key clears it. See [alerts](alerts.md).

![A build in the right terminal sends a notification, the pane gets a waiting edge and a ring in the rail, the Dashboard row counts it, Cmd+J goes back, and typing clears it](images/demos/alerts.gif)

## One question, two agents

Pick who a chat goes to, then hand it to another agent. The brief is typed in, and you send it.

![Picking an agent, asking a question, and handing the chat to a second agent beside the first](images/demos/agents.gif)

## Documents

Read a plan, follow its link to a decision, come back and add a step.

![Reading a plan, opening the decision it links to, then adding a fourth step with the preview beside it](images/demos/documents.gif)

## Finding things

Cmd+O for a document, Cmd+Shift+F for words in all of them, Cmd+Shift+O for a project and Cmd+K for every command.

![Opening a document by name, searching all documents for a word, changing project, and going to the dashboard from the palette](images/demos/find.gif)

## Calendar

A week of two calendars and your own hours. A click on a free time plans an hour, and a click on the plan opens its day.

![Choosing a project, planning an hour on Thursday with a click, and opening that day](images/demos/calendar.gif)

## Worklog

A timer with a pause, your hours beside the agents' run time, and the cover of a break. The break is started for the recording, not waited for.

![Pausing and stopping a timer, a table of hours and agent run time, and a break that covers the window](images/demos/worklog.gif)

## Usage

What is left, from the top right of any screen, then every figure. The figures are made up.

![Opening the usage panel from the top bar, then the usage page with its daily chart](images/demos/usage.gif)

## A phone beside the code

A running emulator. Taps go to the device, and its screen can be attached to a question. The phone is a drawing with no real app.

![A running Android emulator beside a chat: a tap opens a line, a button is pressed, and the screen is attached to a new chat](images/demos/preview.gif)

Touch on a simulator: the question before the install, the start, and back to the picture. The hub's page is a system web view, which the app's own pictures leave out, so the live part is not filmed. The space where it goes is empty here.

![A made-up simulator beside a chat: Control this simulator asks before installing, then starts, then goes back to the picture](images/demos/touch.gif)

## Themes

Krang, Midnight, Graphite and Clay, dark and light.

![The settings panel going through four themes, in dark and then in light](images/demos/themes.gif)

## Billing

Your login by default. A key exported before the app started is named, and chats ignore it. A made-up key typed for Claude Code shows only as dots.

![The Billing section: a warning names an exported key, Claude Code is switched to API key, a made-up key is typed as dots, then it goes back to the login](images/demos/billing.gif)

## Search chats

Two words typed, the results with the words marked, and the chat opened at the match. Up and Down move between the matches in it.

![Search chats finds the chats that say blank date, opens one at the message, then steps between its matches](images/demos/search.gif)

## Plugins

What each agent has installed, one plugin opened, and one switched off after the question that shows the command.

![The plugins page: rows by tokens each turn, release-notes opened with its hooks and grants, then Switch off asked and answered](images/demos/plugins.gif)
