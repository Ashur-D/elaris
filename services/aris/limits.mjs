const minute = 60_000;
const hour = 60 * minute;

export function limits(now = Date.now, random = Math.random) {
  let answers = [];
  let requests = [];
  let chats = [];
  let drawings = [];
  const blocked = new Map();
  const refused = new Map();
  const reminded = new Map();
  let refusals = [];
  const used = (list, span, user) =>
    list.filter(entry => now() - entry.time < span && (user === undefined || entry.user === user)).length;
  const within = (times, user, span) => now() - (times.get(user) ?? -Infinity) < span;

  return {
    busy: (user, member) => member ? used(requests, minute, user) >= 15 || used(requests, minute) >= 60 :
      used(answers, minute, user) >= 3 || used(answers, hour, user) >= 15 ||
      used(answers, minute) >= 8 || used(answers, hour) >= 60 || used(answers, 24 * hour) >= 400,
    asked(user, member) {
      if (member) requests = [...requests.filter(({ time }) => now() - time < minute), { user, time: now() }];
      else answers = [...answers.filter(({ time }) => now() - time < 24 * hour), { user, time: now() }];
    },
    chattedOut: user => within(blocked, user, hour) || used(chats, hour, user) >= 3 || used(chats, hour) >= 10,
    chatted(user) {
      chats = [...chats.filter(({ time }) => now() - time < hour), { user, time: now() }];
    },
    block: user => blocked.set(user, now()),
    // Counts a picture as it's started, so asking again while Aris draws doesn't get around the cap. Returns a way to give it back.
    drew(user) {
      const drawing = { user, time: now() };
      drawings = [...drawings.filter(({ time }) => now() - time < hour), drawing];
      return () => { drawings = drawings.filter(entry => entry !== drawing); };
    },
    // How many minutes until someone can have another picture, or 0 if they can now.
    drawnOut(user) {
      const mine = drawings.filter(entry => entry.user === user && now() - entry.time < hour);
      return mine.length < 2 ? 0 : Math.ceil((mine.at(-2).time + hour - now()) / minute);
    },
    // Whether to show 🚫 this time: always once an hour, then only now and then.
    refuse(user) {
      if (within(refused, user, hour)) return random() < 0.25;
      refused.set(user, now());
      return true;
    },
    // Whether a channel needs the rules: several people turned down again and again, and no reminder there for three hours.
    remind(user, channel) {
      refusals = [...refusals.filter(({ time }) => now() - time < 30 * minute), { user, channel, time: now() }];
      const here = refusals.filter(entry => entry.channel === channel);
      if (here.length < 5 || new Set(here.map(entry => entry.user)).size < 2 || within(reminded, channel, 3 * hour)) return false;
      reminded.set(channel, now());
      return true;
    },
  };
}
