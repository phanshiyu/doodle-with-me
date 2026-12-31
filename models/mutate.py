#!/usr/bin/env python3
"""Breaks one guard of the turn-taking model at a time. The checker must object to every one.
A break that only a temporal property can notice is checked with Live.cfg, the rest with Turns.cfg.

usage: mutate.py JAVA TLA2TOOLS_JAR [RULE]
With a rule, only the breaks that rule has to notice.
"""
import pathlib, subprocess, sys, tempfile

HERE = pathlib.Path(__file__).parent / "turns"
SPEC, CONFIG = (HERE / "Turns.tla").read_text(), (HERE / "Turns.cfg").read_text()
LIVE = (HERE / "Live.cfg").read_text()
INK = (HERE / "Ink.cfg").read_text()
CASES = [
    ("a nod after the agent finished is dropped", 'kept == final # "none" /\\ (~Live \\/ answers)\n', 'kept == final # "none" /\\ (floor # "ducked" \\/ answers)\n', "NoAnswerIsLost"),
    ("a yes over a question is dropped", 'kept == final # "none" /\\ (~Live \\/ answers)\n', 'kept == final # "none" /\\ ~Live\n', "YesToAQuestionIsKept"),
    ("listen gets the yes while the question plays", "/\\ ~Early(Ready)\n  /\\ tooSoon' = (tooSoon \\/ Early(Ready)) /\\ sent' = FALSE /\\ UNCHANGED <<doubted, pastSure>>\n  /\\ UNCHANGED <<ink, objected, lateInk, wrongDrop>>\n  /\\ HandOver", "/\\ tooSoon' = (tooSoon \\/ Early(Ready)) /\\ sent' = FALSE /\\ UNCHANGED <<doubted, pastSure>>\n  /\\ UNCHANGED <<ink, objected, lateInk, wrongDrop>>\n  /\\ HandOver", "QuestionEndsFirst"),
    ("listen never hands an early yes over", "/\\ ~Early(Ready)\n  /\\ tooSoon' = (tooSoon \\/ Early(Ready)) /\\ sent' = FALSE /\\ UNCHANGED <<doubted, pastSure>>\n  /\\ UNCHANGED <<ink, objected, lateInk, wrongDrop>>\n  /\\ HandOver", "/\\ ~(Ready \\subseteq early)\n  /\\ tooSoon' = (tooSoon \\/ Early(Ready)) /\\ sent' = FALSE /\\ UNCHANGED <<doubted, pastSure>>\n  /\\ UNCHANGED <<ink, objected, lateInk, wrongDrop>>\n  /\\ HandOver", "AllWordsArrive"),
    ("a hook gets the yes while the question plays", "hook' = Ready\n  /\\ ~Early(Ready)\n", "hook' = Ready\n", "QuestionEndsFirst"),
    ("the page plays a sentence that was stopped", "(IF m.n > pageDead THEN Append(line, m.n) ELSE line)", "Append(line, m.n)", "StoppedStaysStopped"),
    ("stop leaves the queue alone", "line' = SelectSeq(line, LAMBDA n : n > m.n)", "line' = line", "StoppedStaysStopped"),
    ("a waiting listen is left waiting on words that went out", 'THEN agent\' = "away" /\\ aside\' = "told"\n  ELSE', 'THEN aside\' = "owed" /\\ UNCHANGED agent\n  ELSE', "NeverBothWait"),
    ("a later listen waits on words that went out", 'IF aside = "owed"\n     THEN', 'IF FALSE\n     THEN', "NeverBothWait"),
    ("say hands over what a hook is showing", [("SayReturnsWords ==\n  /\\ hook = {} /\\ held = {}", "SayReturnsWords ==\n  /\\ held = {}"), ("Ready == waiting \\ hook", "Ready == waiting")], "", "NothingToldTwice"),
    ("a stop throws away what it stopped", "/\\ held' = held \\cup {text[n] : n \\in LiveNumbers}", "/\\ held' = held", "Accounted"),
    ("sentences are thrown away without words", "/\\ IF real\n     THEN", "/\\ IF TRUE\n     THEN", "OnlyWordsThrowAway"),
    ("what is thrown away is not named", "/\\ named' = named \\cup unsaid /\\ unsaid' = {}", "/\\ unsaid' = {} /\\ UNCHANGED named", "Accounted"),
    ("a say written before the words could be read answers them", "SayQueues ==\n  /\\ ~sent  \\* one written before the words could be read is not an answer to them\n", "SayQueues ==\n", "EarlySayAnswersNothing"),
    ("a say is queued past words speech was sure of", "/\\ waiting \\ doubted = {} /\\ open = {}", "/\\ open = {}", "NoSayPastSureWords"),
    ("say talks over the person", '/\\ (person = "quiet" \\/ floor = "ducked" \\/ Noise)', "", "NeverTalksOverThem"),
    ("a nod stops the agent", '/\\ (w = "sure" \\/', '/\\ (w \\in {"sure", "nod"} \\/', "NodNeverStops"),
    ("sound without words stops the agent", '/\\ (w = "sure" \\/', "/\\ (w = \"sure\" \\/ (w = \"none\" /\\ ticks' = Patience) \\/", "SoundNeverStops"),
    ("unsure words stop at the first reading", '(w \\in Doubt /\\ w = words))\n          THEN', "w \\in Doubt)\n          THEN", "UnsureNeverStopsAlone"),
    ("sure words over noise do not stop", ' \\/ Live) /\\ (w', ') /\\ (w', "SureWordsStop"),
    ("the voice stays ducked under noise", "/\\ ticks' = Patience\n               THEN floor' = \"free\" /\\ Post", "/\\ FALSE\n               THEN floor' = \"free\" /\\ Post", "SoundGivesVoiceBack"),
    ("a remark without words is handed over", 'kept == final # "none" /\\ (~Live \\/ answers)', "kept == ~Live", "OnlyWordsAreTold"),
    ("the sound is forgotten at each pause", "sound' = IF open' = {} THEN {} ELSE sound", "sound' = {}", "OpenWordsKeepTheirSound"),
    ("a finished remark stays in the sound", '''sound' = IF person = "talking" THEN {remark} ELSE {}''', "UNCHANGED sound", "FinishedIsForgotten"),
    ("a nod never hands the floor back", 'Post([kind |-> "resume", n |-> sentence])\n     ELSE', "UNCHANGED chan\n     ELSE", "PageAgrees"),
    ("a tool call is held over words", '/\\ Ready = {}\n  /\\ unsaid_reply = "owes"', '/\\ unsaid_reply = "owes"', "OneHoldForEachRemark"),
    ("a tool call is held again for the same words", "/\\ unsaid_reply' = \"asked\" /\\ asked' = TRUE", "/\\ UNCHANGED unsaid_reply /\\ asked' = TRUE", "OneHoldForEachRemark"),
    ("a sound is still to be mentioned after words", "/\\ mumble' = \"no\"", "/\\ UNCHANGED mumble", "NoMumbleOverWords"),
    ("an objection leaves what was kept alone", 'Scrapped(f) == [d \\in DOMAIN f |-> IF f[d] = "kept" THEN "dropped" ELSE f[d]]', "Scrapped(f) == f", "NoInkAfterObjection"),
    ("words keep the drawings although somebody objected", '(IF objected THEN "dropped" ELSE "kept")\n                       ELSE ink[t]]', '"kept"\n                       ELSE ink[t]]', "NoInkAfterObjection"),
    ("drawings are dropped without an objection", '(IF objected THEN "dropped" ELSE "kept")\n                       ELSE ink[t]]', '"dropped"\n                       ELSE ink[t]]', "OnlyObjectionDrops"),
    ("a kept drawing waits for the person to be quiet", "  /\\ ~objected\n  /\\ lateInk' = (lateInk \\/ objected)", "  /\\ ~objected /\\ person = \"quiet\"\n  /\\ lateInk' = (lateInk \\/ objected)", "KeptNeverWaits"),
    ("a drawing that was dropped is never named", 'DroppedIn(f) == {d \\in DOMAIN f : f[d] = "dropped"}', "DroppedIn(f) == {}", "EveryDrawingEnds"),
    ("the pen never gets to the kept drawings", "/\\ WF_vars(KeptDraws)", "/\\ TRUE", "EveryDrawingEnds"),
    ("words given to a dying hook are forgotten", "/\\ deaths' = deaths + 1 /\\ hook' = {}\n  /\\ UNCHANGED <<mumble, quietly, dropped, speech,",
     "/\\ deaths' = deaths + 1 /\\ hook' = {} /\\ waiting' = waiting \\ hook\n  /\\ UNCHANGED <<mumble, quietly, dropped, person, ticks, words, remark, open, sound,", "AllWordsArrive"),
]
java, jar, *only = sys.argv[1:]
bad = 0
for name, old, new, rule in CASES:
    if only and rule not in only:
        continue
    pairs = old if isinstance(old, list) else [(old, new)]
    if any(SPEC.count(before) != 1 for before, _ in pairs):
        raise SystemExit(f"{name}: the guard is no longer in the model")
    broken = SPEC
    for before, after in pairs:
        broken = broken.replace(before, after)
    with tempfile.TemporaryDirectory() as folder:
        d = pathlib.Path(folder)
        (d / "Turns.tla").write_text(broken)
        ink = rule in INK.split("PROPERTIES")[1]
        live = ink or rule in LIVE.split("PROPERTIES")[1]
        head = (INK if ink else LIVE).split("PROPERTIES")[0] if live else CONFIG.split("INVARIANTS")[0]
        section = "PROPERTIES" if live else "INVARIANTS"
        (d / "Turns.cfg").write_text(f"{head}{section}\n  {rule}\nCHECK_DEADLOCK FALSE\n")
        run = subprocess.run([java, "-Xmx1g", "-XX:+UseParallelGC", "-cp", jar, "tlc2.TLC", "-workers", "4", "Turns.tla"],
                             cwd=d, capture_output=True, text=True, timeout=900)
    caught = f"Invariant {rule} is violated" in run.stdout or "Temporal properties were violated" in run.stdout
    bad += not caught
    print("caught" if caught else "MISSED", "-", name, f"({rule})", "" if caught else run.stdout[-400:])
sys.exit(bool(bad))
