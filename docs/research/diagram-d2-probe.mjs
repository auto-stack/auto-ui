// Run in a disposable directory with @d2lang/d2@0.4.0. See the Diagram design.
// The optional argument names a directory for the three architecture previews.
import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { D2 } from '@d2lang/d2'

const architecture = `direction: right
ui: AutoUI
services: 服务层 {
  api: 订单接口
  worker: 消息处理
}
stores: 存储层 {
  db: 订单库 {shape: cylinder}
  mq: 消息队列 {shape: queue}
}
ui -> services.api: 提交
services.api -> stores.db: 读
services.api -> stores.db: 写
services.api -> stores.mq: 通知
stores.mq -> services.worker: 消费
services.worker -> services.worker: 重试
services.worker -> stores.db: 更新`

const sql = `users: {shape: sql-table; id: int; nick: text}
orders: {shape: sql-table; id: int; owner: int}
orders.owner -> users.id`
const sequence = `shape: sequence-diagram
client -> api: 请求
api -> api: 重试
api -> client: 应答`
const boards = `a -> b
steps: {next: { b -> c }}`

function geometry({ shapes, connections }) {
  return {
    nodes: shapes.map(({ id, pos, width, height }) => [id, pos, width, height]),
    edges: connections.map(({ id, route, isCurve }) => [id, route, isCurve]),
  }
}

const dir = process.argv[2]
if (dir) await mkdir(dir, { recursive: true })
const d2 = new D2()
try {
  for (const layout of ['dagre', 'elk', 'tala']) {
    const compile = source => d2.compile(source, { layout })
    const { diagram, renderOptions } = await compile(architecture)
    assert.equal(diagram.shapes.length, 7)
    assert.equal(diagram.connections.length, 7)
    for (const { pos, width, height } of diagram.shapes) {
      assert.ok([pos.x, pos.y, width, height].every(Number.isFinite))
      assert.ok(width > 0 && height > 0)
    }
    for (const { route } of diagram.connections) {
      assert.ok(route.length >= 2 && route.every(p => Number.isFinite(p.x) && Number.isFinite(p.y)))
    }
    const svg = await d2.render(diagram, renderOptions)
    assert.match(svg, /<svg\b/)
    if (dir) await writeFile(join(dir, layout + '.svg'), svg)
    const repeated = (await compile(architecture)).diagram
    const sameGeometry = JSON.stringify(geometry(diagram)) === JSON.stringify(geometry(repeated))
    const swapped = (await compile(architecture.replace(': 读', ': 临时').replace(': 写', ': 读')
      .replace(': 临时', ': 写'))).diagram
    const readId = g => g.connections.find(e => e.label === '读').id

    const er = await compile(sql)
    const edge = er.graph.edges[0]
    assert.deepEqual([edge.srcTableColumnIndex, edge.dstTableColumnIndex], [1, 0])
    const { src, dst } = er.diagram.connections[0]
    assert.deepEqual([src, dst], ['orders', 'users'])
    const seq = (await compile(sequence)).diagram
    assert.equal(seq.shapes.length, 2)
    assert.equal(seq.connections.filter(e => e.label).length, 3)
    const root = (await compile(boards)).diagram
    assert.equal(root.connections.length, 1)
    assert.equal(root.steps[0].connections.length, 2)
    console.log(JSON.stringify({
      layout, sameGeometry, readIds: [readId(diagram), readId(swapped)],
      routePoints: diagram.connections.map(e => e.route.length),
      curves: diagram.connections.filter(e => e.isCurve).length,
      sql: [src, edge.srcTableColumnIndex, dst, edge.dstTableColumnIndex],
      sequenceConnections: seq.connections.length,
      boardEdges: [root.connections.length, root.steps[0].connections.length],
    }))
  }
} finally {
  await d2.dispose()
}
