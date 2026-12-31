// INTENTIONALLY VULNERABLE FIXTURE — used only by MeerkatGuard tests/scans.
// Never deploy this code.
const express = require('express');
const app = express();
app.use(express.json());
app.use(require('cors')({ origin: true })); // skill 20: open CORS

const SECRET_KEY = 'sk-1234567890abcdefghijklmnopqrstuv'; // skill 10/11: leaked secret

app.post('/login', async (req, res) => {
  const user = await db.findUser(req.body.email);
  if (user.password === req.body.password) { // skill 02: plaintext compare
    res.json(user); // skill 14: whole user object (incl. password hash/email)
  }
});

app.get('/users/:id', async (req, res) => {
  const profile = await db.query(`SELECT * FROM users WHERE id = ${req.params.id}`); // skill 15 + 03 IDOR
  res.json(profile);
});

app.post('/register', async (req, res) => {
  await db.create({ ...req.body }); // skill 05: mass assignment (role: "admin")
  res.json({ ok: true });
});

app.post('/checkout', async (req, res) => {
  const total = req.body.price * req.body.quantity; // skill 07: client price
  res.json({ total });
});

app.post('/webhook', (req, res) => {
  // skill 08: no signature verification
  res.json({ received: true });
});

app.post('/admin/delete-all', (req, res) => { // skill 04: no role check
  db.deleteAll();
  res.json({ ok: true });
});

app.get('/fetch', async (req, res) => {
  const r = await fetch(req.query.url); // skill 18: SSRF
  res.send(await r.text());
});

app.get('/search', (req, res) => {
  res.send(`<div>${req.query.q}</div>`); // skill 16: XSS reflection
});

app.listen(3000);
module.exports = app;
