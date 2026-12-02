import { useState } from 'react'
import { Extended } from '@/app/mode'
import type { OfficeDiff } from '@/lib/types'
import { t } from '@/strings'

/** Rows shown before «Показать все» (prototype chat.html: 4 rows and a link). */
export const OFFICE_ROWS = 6

// The office edit diff as the prototype's table: Где | Было | Стало; removed values are struck
// through on the danger tint, new values on the success tint, an empty side is «—».
export function OfficeDiffTable({ diff }: { diff: OfficeDiff }) {
  const [all, setAll] = useState(false)
  const rows = all ? diff.changes : diff.changes.slice(0, OFFICE_ROWS)
  const hidden = diff.changes.length - rows.length
  const notListed = diff.total - diff.changes.length
  return (
    <div className="mt-2" data-testid="office-diff">
      <table className="office-diff">
        <thead>
          <tr>
            <th scope="col">{t.officeWhere}</th>
            <th scope="col">{t.officeBefore}</th>
            <th scope="col">{t.officeAfter}</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((c, i) => (
            <tr key={i}>
              <td className="where">{c.where}</td>
              {c.before ? (
                <td className="del">
                  <span className="sr-only">{t.officeBefore}: </span>
                  {c.before}
                </td>
              ) : (
                <td className="muted">{t.officeEmpty}</td>
              )}
              {c.after ? (
                <td className="add">
                  <span className="sr-only">{t.officeAfter}: </span>
                  {c.after}
                </td>
              ) : (
                <td className="muted">{t.officeEmpty}</td>
              )}
            </tr>
          ))}
        </tbody>
      </table>
      {hidden > 0 && (
        <button type="button" className="link-btn mt-2 text-small" onClick={() => setAll(true)}>
          {t.officeShowAll(diff.changes.length)}
        </button>
      )}
      {all && notListed > 0 && <p className="mt-1 mb-0 text-small text-fg-2">{t.officeMore(notListed)}</p>}
      {diff.previews && (
        <Extended>
          <pre className="code mt-2" data-testid="office-previews">
            {`${t.officePreview}:\n${diff.previews.before}\n${diff.previews.after}`}
          </pre>
        </Extended>
      )}
    </div>
  )
}
