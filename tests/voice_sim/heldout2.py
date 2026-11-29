# Read by tests/voice_sim/simulate.py (exec'd with add() and CASES in scope); not a test module itself.
# Second held-out set: written before the keyword layer, never used to tune anything.
add("time", "casual", ["sorry what time is it", "what time've we got", "time please kari", "what's the time again", "how's the time looking"], "time")
add("time", "vague", ["time?", "clock please", "what o'clock is it", "what's the time now then"], "time")
add("date", "casual", ["what's the date then", "what date is it again", "today is what date", "what's todays date please", "which day is today"], "time")
add("timer", "casual", ["can you time 12 minutes", "set a twelve minute timer please", "12 minute timer for the rice", "start timing 12 minutes", "i need a 12 minute timer"], "timer", secs=720)
add("timer", "vague", ["timer twelve minutes", "12 minutes timer please", "twelve min timer", "timer twelve"], "timer", secs=720)
add("timer_left", "casual", ["how much longer on the timer", "how long until the timer goes off", "when does the timer go off", "how long left on my timer", "is the timer almost done"], "next_reminder")
add("cancel_timer", "casual", ["stop the countdown", "cancel the countdown", "i don't need the timer anymore", "switch the timer off", "turn my timer off"], "cancel_timer")
add("remind_clock", "casual", ["remind me at 7:15 pm to feed the dog", "at 7:15 tonight remind me to feed the dog", "can you remind me to feed the dog at quarter past seven tonight", "remind me to feed the dog at 7:15 this evening"], "remind", h=19, m=15, note="dog")
add("remind_clock", "niche", ["feed the dog at 7:15 pm remind me", "don't let me forget to feed the dog at 7:15 pm", "give me a reminder at 7:15 pm to feed the dog", "set a 7:15 pm reminder to feed the dog"], "remind", h=19, m=15, note="dog")
add("remind_rel", "casual", ["remind me in 40 minutes to take the bread out", "in forty minutes remind me to take the bread out", "remind me to take the bread out in about forty minutes", "ping me in 40 minutes to take the bread out"], "remind", mins=40, note="bread")
add("remind_day", "casual", ["remind me tomorrow at 8 am to buy milk", "tomorrow morning at 8 remind me to buy milk", "remind me to buy milk at 8 tomorrow morning", "set a reminder to buy milk tomorrow at 8 am"], "remind", h=8, m=0, day=1, note="milk")
add("alarm", "casual", ["set an alarm for half past six in the morning", "wake me at 6:30 tomorrow morning", "i want an alarm at 6:30 am", "alarm for 6:30 in the morning"], "remind", h=6, m=30)
add("next_reminder", "casual", ["what's my next reminder then", "have i got any reminders", "any reminders set", "what reminders have i got", "when's the next reminder"], "next_reminder")
add("cancel_reminder", "casual", ["cancel my next reminder", "remove my reminder", "i don't need that reminder", "delete that reminder please", "turn off my alarm"], "cancel_reminder")
add("remember", "casual", ["remember my bike lock code is 7731", "remember that my bike lock code is 7731", "make a note that my bike lock code is 7731"], "remember", note="7731")
add("memories", "casual", ["what have you remembered about me", "what do you have on me", "what do you remember about me then", "list what you know about me"], "memories")
add("mail", "casual", ["have i got mail", "check my emails please", "any new emails for me", "read me my inbox", "got any emails"], "mail")
add("calendar", "casual", ["what's on my agenda", "what do i have on today", "what have i got on today", "anything in my calendar", "what's on the calendar"], {"calendar", "briefing"})
add("blackboard", "casual", ["what's due this week on blackboard", "do i have homework due", "what coursework is due", "any assignments this week"], "blackboard")
add("briefing", "casual", ["give me a quick briefing", "what's going on today", "brief me please", "morning kari"], {"briefing", "calendar"})
add("weather", "casual", ["is it going to be cold today", "should i take an umbrella", "what's the weather doing", "how warm is it today", "is it nice outside"], "tool:weather")
add("hush", "casual", ["okay stop now", "stop it", "quiet please", "be quiet now", "alright stop talking"], "hush")
add("volume", "casual", ["can you be louder", "turn yourself up", "turn yourself down", "you're a bit loud", "volume up a bit"], "volume")
add("speed", "casual", ["slow it down", "talk quicker", "can you speed up a bit", "speak more slowly"], "voice_speed")
add("thanks", "casual", ["thanks so much", "thank you kari", "brilliant thanks", "great thank you", "nice one thanks"], "thanks")
add("bye", "casual", ["night night kari", "goodbye kari", "see ya", "bye for now", "that's all for now"], "bye")
add("repeat", "casual", ["what did you just say", "repeat that please", "could you say that again", "sorry can you repeat"], "repeat")
add("undo", "casual", ["undo the last thing", "cancel that please", "undo please", "no undo that"], "undo")
add("help", "casual", ["what can you do for me", "what things can you do", "what are your commands", "how can you help me"], "help")
add("game_mode", "casual", ["switch on game mode", "put game mode on", "game mode please"], "game_mode")
add("leave_game", "casual", ["turn off game mode", "game mode off", "stop game mode"], "leave_game")
add("goals", "casual", ["what goals have i got", "list my goals please", "tell me my goals"], "goals")
add("scan", "casual", ["why is my pc running slow", "my computer keeps freezing", "what's using my memory"], "scan")
add("vram", "casual", ["how much vram have i got free", "how's my vram", "check my vram"], "vram")
add("screen", "casual", ["have a look at my screen", "look at what's on my screen", "check my screen"], "screen")

for p in ["what time is the football on", "how long does it take to get to london", "what's the date of easter this year",
          "my brother's birthday is in june", "can you stop people being mean", "the timer on my oven is broken",
          "i have so many emails to answer", "my calendar app crashed", "is the homework due tomorrow hard",
          "what's the weather like in the sahara", "thanks to you i passed", "goodbye is a sad word",
          "repeat the alphabet", "undo is a computer word", "what can a frog do", "game of the year was great",
          "remember to breathe is good advice", "how loud is a jet engine", "who sings slow down",
          "the clock on the wall is wrong", "i'm going to be late tomorrow", "what's on netflix",
          "my sister reminded me about the party", "alarm clocks are annoying", "check out this song"]:
    CASES.append(("(stay chat)", "chat", p, {None}, {}))
