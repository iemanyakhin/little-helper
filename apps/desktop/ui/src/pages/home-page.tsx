import { Card, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { LEGACY } from '@/lib/tauri'
import { t } from '@/strings'

export function HomePage() {
  return (
    <div className="mx-auto max-w-(--lh-size-content-max) px-8 pt-7 pb-12">
      <h1 className="m-0 text-title font-semibold">{t.homeTitle}</h1>
      <p className="mt-1 mb-6 text-fg-2">{t.homeLead}</p>
      <Card>
        <CardHeader>
          <CardTitle>{t.navLegacy}</CardTitle>
          <CardDescription>{t.homeLegacyText}</CardDescription>
        </CardHeader>
        <CardFooter>
          <Button variant="primary" asChild>
            <a href={LEGACY.chat}>{t.homeOpenChat}</a>
          </Button>
          <Button asChild>
            <a href={LEGACY.memory}>{t.homeOpenMemory}</a>
          </Button>
          <Button variant="ghost" asChild>
            <a href="#/components">{t.homeOpenComponents}</a>
          </Button>
        </CardFooter>
      </Card>
    </div>
  )
}
