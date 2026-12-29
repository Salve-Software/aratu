#import <UIKit/UIKit.h>

// Decides whether a drag is for the app of the view that has it, or for what is around that view: a list, a
// pager, a sheet, or the swipe back of a navigation controller. Those wait until it has decided.
@interface AratuDragGate : UIGestureRecognizer
@end
