import test from 'node:test'
import assert from 'node:assert/strict'
import { duracion } from '../src/duracion.mjs'

test('conserva los segundos de dos cifras', () => {
  assert.equal(duracion(75), '01:15')
})

test('rellena con cero los segundos de una cifra', () => {
  assert.equal(duracion(65), '01:05')
  assert.equal(duracion(0), '00:00')
})
