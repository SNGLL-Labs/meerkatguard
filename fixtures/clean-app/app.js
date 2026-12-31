// Clean fixture: implements the controls MeerkatGuard's deterministic rules look for.
const express = require('express');
const argon2 = require('argon2');
const { z } = require('zod');
const rateLimit = require('express-rate-limit');
const app = express();
app.use(express.json());
app.use(rateLimit({ windowMs: 60000, max: 100 })); // skill 21

const loginSchema = z.object({ email: z.string().email(), password: z.string().min(8) }); // skill 06

async function requireAuth(req, res, next) { // skill 01
  if (!req.user) return res.status(401).json({ error: 'unauthorized' });
  next();
}
function requireAdmin(req, res, next) { // skill 04
  if (req.user.role !== 'admin') return res.status(403).json({ error: 'forbidden' });
  next();
}

app.post('/login', async (req, res) => {
  const { email, password } = loginSchema.parse(req.body);
  const user = await db.findUserByEmailParameterized(email); // skill 15
  const ok = user && (await argon2.verify(user.passwordHash, password)); // skill 02
  if (!ok) return res.status(401).json({ error: 'invalid credentials' });
  res.json({ id: user.id, email: user.email }); // skill 14: explicit fields only
});

app.get('/users/:id', requireAuth, async (req, res) => {
  // skill 03: ownership scoping
  const profile = await db.findProfileForUser({ id: req.params.id, userId: req.user.id });
  res.json(profile);
});

app.post('/admin/delete-all', requireAuth, requireAdmin, (req, res) => res.json({ ok: true }));

app.get('/health', (req, res) => res.json({ status: 'ok' })); // skill 25
const pool = db.createPool({ connectionLimit: 10, timeout: 5000 }); // skill 25 pooling/timeouts

module.exports = app;
